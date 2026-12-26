mod model;
use occura::recurrence::*;
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence;

fn config() -> ProptestConfig {
    ProptestConfig {
        failure_persistence: Some(Box::new(FileFailurePersistence::WithSource(
            "proptest-regressions",
        ))),
        ..ProptestConfig::default()
    }
}
proptest! {
    #![proptest_config(config())]
    #[test]
    fn reference(input in any::<[u8;12]>()) {
        model::check(input);
    }

    // Invert a piecewise clock by trying every distinct offset in each
    // interval. Literal matching includes every inverse, even across a fold.
    #[test]
    fn invert_clock(old in -43200i32..43200, delta in 1i32..7201,
                    forward in any::<bool>(), distance in -7201i64..7202) {
        let new = if forward {old+delta} else {old-delta};
        let transition=Transition{at:Instant::from_unix(0).unwrap(),offset:new};
        let changes=[transition];
        let z=Zone::new("Test","1",old,&changes).unwrap();
        let local=i64::from(old)+distance;
        let nominal=Instant::from_unix(local).unwrap().to_string();
        let schedule=Schedule::parse(&format!("DTSTART;TZID=Test:{}",nominal.trim_end_matches('Z'))).unwrap();
        let plan=schedule.compile_in(z,LITERAL_CLOCK).unwrap();
        let expected:Vec<_>=[old,new].into_iter().map(|o|local-i64::from(o))
            .filter(|&t| t+i64::from(if t<0{old}else{new})==local)
            .map(|t|Instant::from_unix(t).unwrap()).collect();
        let page=plan.between(Instant::from_unix(-20000).unwrap()..Instant::from_unix(20000).unwrap(),Limits::default()).unwrap();
        prop_assert_eq!(page.items,expected);
    }

    #[test]
    fn text_is_total(s in ".{0,256}"){
        if let Ok(schedule)=Schedule::parse(&s) {
            prop_assert_eq!(schedule.source(),s.as_str());
        }
        if let Ok(rule)=RRule::parse(&s){
            prop_assert_eq!(rule.source(),s.as_str());
        }
    }
}

proptest! {
    #![proptest_config(config())]
    #[test]
    fn ordered_month(year in 1900i32..2100, month in 1u32..13, rank in 1i32..=18, reverse in any::<bool>()){
        use chrono::{Datelike,NaiveDate,Months};
        let mut first=NaiveDate::from_ymd_opt(year,month,1).unwrap();
        let mut expected=Vec::new();
        for _ in 0..12 {
            let mut weekdays:Vec<_>=first.iter_days().take_while(|d|d.month()==first.month()).filter(|d|d.weekday().number_from_monday()<=5).collect();
            if reverse{weekdays.reverse()}
            expected.push(tstamp(weekdays[rank as usize-1]));
            first=first+Months::new(1);
        }
        let position=if reverse{-rank}else{rank};
        let s=Schedule::parse(&format!("DTSTART:{}\nRRULE:FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS={position}",expected[0])).unwrap();
        let p=s.compile().unwrap();
        let page=p.between(expected[0]..tstamp(first), Limits::default()).unwrap();
        prop_assert_eq!(page.items,expected);
    }
}
fn tstamp(d: chrono::NaiveDate) -> Instant {
    Instant::from_unix(d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp()).unwrap()
}

#[test]
fn civil_projection_across_leap_day() {
    let s =
        Schedule::parse("DTSTART;VALUE=DATE:20240227\nRRULE:FREQ=DAILY;UNTIL=20240302").unwrap();
    for offset in [-36000, 0, 20700, 43200] {
        let z = Zone::new("Test", "fixed", offset, &[]).unwrap();
        let p = s.compile_in(z, PRE_TRANSITION).unwrap();
        let a = chrono::NaiveDate::from_ymd_opt(2024, 2, 27).unwrap();
        let b = chrono::NaiveDate::from_ymd_opt(2024, 3, 2).unwrap();
        let stamps: Vec<_> = a
            .iter_days()
            .take_while(|d| *d <= b)
            .map(|d| d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() - i64::from(offset))
            .collect();
        let page = p
            .between(
                "20240225T000000Z".parse::<Instant>().unwrap().."20240305T000000Z".parse().unwrap(),
                Limits::default(),
            )
            .unwrap();
        assert_eq!(
            page.items
                .iter()
                .map(|t| t.unix_seconds())
                .collect::<Vec<_>>(),
            stamps
        );
    }
}

/// Independent ISO oracle over every possible Gregorian year shape.
#[test]
fn iso_week_cycle() {
    use chrono::{Datelike, NaiveDate};
    let start = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap();
    let end = NaiveDate::from_ymd_opt(2400, 1, 1).unwrap();
    let days: Vec<_> = start.iter_days().take_while(|d| *d < end).collect();
    for wk in [1, 52, 53, -1, -53] {
        let expected: Vec<_> = days
            .iter()
            .copied()
            .filter(|d| {
                let iso = d.iso_week();
                let n = NaiveDate::from_ymd_opt(iso.year(), 12, 28)
                    .unwrap()
                    .iso_week()
                    .week() as i32;
                iso.week() as i32 == if wk > 0 { wk } else { n + 1 + wk }
            })
            .map(tstamp)
            .collect();
        let s = Schedule::parse(&format!(
            "DTSTART:{}\nRRULE:FREQ=YEARLY;BYWEEKNO={wk};BYDAY=MO,TU,WE,TH,FR,SA,SU",
            expected[0]
        ))
        .unwrap();
        let got = s
            .compile()
            .unwrap()
            .between(
                tstamp(start)..tstamp(end),
                Limits {
                    work: 10000,
                    items: 5000,
                },
            )
            .unwrap();
        assert_eq!(got.more, None);
        assert_eq!(got.items, expected, "week {wk}");
    }
}

proptest! {
    #![proptest_config(config())]

    // Enumerate the domain as in ClockList.values. A synchronized DTSTART
    // makes the first day observable through public expansion.
    #[test]
    fn clock_list(part in 0usize..3, items in prop::collection::vec((0u8..60, any::<bool>()), 0..64)) {
        let (name, width, scale) = [("BYHOUR", 24, 3600), ("BYMINUTE", 60, 60), ("BYSECOND", 60, 1)][part];
        let mut tokens = vec![String::from("0")];
        for &(n, pad) in &items {
            let n = n % width;
            tokens.push(if pad { format!("{n:02}") } else { n.to_string() });
        }
        let rule = format!("FREQ=DAILY;{name}={}", tokens.join(","));
        let parsed = RRule::parse(&rule).unwrap();
        prop_assert_eq!(parsed.source(), rule.as_str());
        let schedule = Schedule::parse(&format!("DTSTART:19700101T000000Z\nRRULE:{rule}")).unwrap();
        let plan = schedule.compile().unwrap();
        let day = Instant::from_unix(0).unwrap()..Instant::from_unix(86_400).unwrap();
        let page = plan.between(day, Limits::default()).unwrap();
        let expected: Vec<_> = (0..width)
            .filter(|&n| n == 0 || items.iter().any(|&(x, _)| x % width == n))
            .map(|n| Instant::from_unix(i64::from(n) * scale).unwrap()).collect();
        prop_assert_eq!(page.items, expected);
    }
}

#[test]
fn clock_list_first_error() {
    for (items, expected) in [
        ("00,60,61", Error::Unsupported(Reason::LeapSecond)),
        ("00,61,60", Error::Invalid(Reason::ClockRange)),
        ("00,,60", Error::Invalid(Reason::ClockRange)),
        ("00,x,60", Error::Invalid(Reason::ClockSyntax)),
        ("00,60,", Error::Unsupported(Reason::LeapSecond)),
        (",00", Error::Invalid(Reason::ClockRange)),
        ("00,", Error::Invalid(Reason::ClockRange)),
    ] {
        assert_eq!(
            RRule::parse(&format!("FREQ=DAILY;BYSECOND={items}")).unwrap_err(),
            expected,
            "{items}"
        );
    }
}

/// A week belongs to the year containing its fourth day. Count those
/// weekdays from each end of the year without computing week-one starts.
#[test]
fn week_year_cycle_all_starts() {
    use chrono::{Datelike, Days, NaiveDate};
    let start = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap();
    let end = NaiveDate::from_ymd_opt(2400, 1, 1).unwrap();
    for (wk, name) in ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
        .iter()
        .enumerate()
    {
        let mut expected = [const { Vec::new() }; 5];
        let positions = [1, 52, 53, -1, -53];
        for date in start.iter_days().take_while(|d| *d < end) {
            let offset = (date.weekday().num_days_from_monday() + 7 - wk as u32) % 7;
            let fourth = date - Days::new(offset.into()) + Days::new(3);
            let last = NaiveDate::from_ymd_opt(fourth.year(), 12, 31).unwrap();
            let forward = 1 + fourth.ordinal0() as i32 / 7;
            let backward = -1 - (last.ordinal() - fourth.ordinal()) as i32 / 7;
            for (n, values) in positions.into_iter().zip(&mut expected) {
                if n == forward || n == backward {
                    values.push(tstamp(date));
                }
            }
        }
        for (n, values) in positions.into_iter().zip(expected) {
            let schedule = Schedule::parse(&format!(
                "DTSTART:{}\nRRULE:FREQ=YEARLY;WKST={name};BYWEEKNO={n};BYDAY=MO,TU,WE,TH,FR,SA,SU",
                values[0]
            ))
            .unwrap();
            let got = schedule
                .compile()
                .unwrap()
                .between(
                    tstamp(start)..tstamp(end),
                    Limits {
                        work: 10000,
                        items: 5000,
                    },
                )
                .unwrap();
            assert_eq!(got.more, None);
            assert_eq!(got.items, values, "WKST={name}, BYWEEKNO={n}");
            let inherited = Schedule::parse(&format!(
                "DTSTART:{}\nRRULE:FREQ=YEARLY;WKST={name};BYWEEKNO={n}",
                values[0]
            ))
            .unwrap();
            let weekday = values[0].unix_seconds().rem_euclid(7 * 86400);
            let expected: Vec<_> = values
                .into_iter()
                .filter(|v| v.unix_seconds().rem_euclid(7 * 86400) == weekday)
                .collect();
            let page = inherited
                .compile()
                .unwrap()
                .between(
                    tstamp(start)..tstamp(end),
                    Limits {
                        work: 10000,
                        items: 5000,
                    },
                )
                .unwrap();
            assert_eq!(page.more, None);
            assert_eq!(page.items, expected, "inherited WKST={name}, BYWEEKNO={n}");
        }
    }
}

proptest! {
    #![proptest_config(config())]

    // Enumerate entire years before positioning. Each year has at least
    // one selected weekday in its first or last ISO week.
    #[test]
    fn annual_selector_product(year in 1900i32..2290, interval in 1i32..5,
        weekday in 0usize..7, position in 1usize..40, skip in 0usize..4, positioned in any::<bool>()) {
        use chrono::{Datelike, NaiveDate};
        let jan = |y| NaiveDate::from_ymd_opt(y, 1, 1).unwrap();
        let mut all = Vec::new();
        for i in 0..8 {
            let y = year + i * interval;
            let mut ticks = Vec::new();
            for day in jan(y).iter_days().take_while(|d| d.year() == y) {
                if !matches!(day.month(), 1 | 12) ||
                    day.weekday().num_days_from_monday() as usize != weekday {
                    continue;
                }
                let iso = day.iso_week();
                let last = NaiveDate::from_ymd_opt(iso.year(), 12, 28).unwrap().iso_week().week();
                if iso.week() != 1 && iso.week() != last {
                    continue;
                }
                for hour in [8, 17] {
                    for minute in [5, 55] {
                        for second in [1, 29, 59] {
                            let tick = day.and_hms_opt(hour, minute, second).unwrap().and_utc().timestamp();
                            ticks.push(Instant::from_unix(tick).unwrap());
                        }
                    }
                }
            }
            for (j, tick) in ticks.iter().enumerate() {
                if !positioned || j == 0 || j + 1 == position || ticks.len() - j == position {
                    all.push(*tick);
                }
            }
        }
        let name = ["MO","TU","WE","TH","FR","SA","SU"][weekday];
        let positions = if positioned { format!(";BYSETPOS=1,{position},-{position}") } else { String::new() };
        let source = format!(
            "DTSTART:{}\nRRULE:FREQ=YEARLY;INTERVAL={interval};BYMONTH=12,1;BYWEEKNO=-1,1;BYDAY={name};BYHOUR=17,8;BYMINUTE=55,5;BYSECOND=59,1,29{positions}",
            all[0]);
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile().unwrap();
        let lo = all[skip];
        let hi = tstamp(jan(year + interval * 8));
        let page = plan.between(lo..hi, Limits { items: all.len(), ..Limits::default() }).unwrap();
        prop_assert_eq!(page.items.as_slice(), &all[skip..]);
        prop_assert_eq!(page.more, None);
        prop_assert_eq!(plan.next(lo, 10000), Ok(Next::At(all[skip+1])));
    }
}

proptest! {
    #![proptest_config(config())]

    // RDATEs reach the bounded set first. In a fold, later nominal
    // rule hits can displace even the first branch of an earlier RDATE.
    #[test]
    fn bounded_transition_collector(
        gap in any::<bool>(),
        width in 1i32..7201,
        step in 1i64..1200,
        count in 1usize..24,
        additions in prop::collection::vec(-2i64..32, 1..32),
        exclusions in prop::collection::vec(-2i64..32, 1..16),
        lo in -9000i64..5000,
        span in 1i64..30000,
        items in 1usize..12,
    ) {
        let instant = |n| Instant::from_unix(n).unwrap();
        let label = |n: i64| instant(n*step).to_string().trim_end_matches('Z').to_owned();
        let labels = |ns: &[i64]| ns.iter().copied().map(label).collect::<Vec<_>>().join(",");
        let source = format!(
            "DTSTART;TZID=Test:{}\nRRULE:FREQ=SECONDLY;INTERVAL={step};COUNT={count}\nRDATE;TZID=Test:{}\nEXDATE;TZID=Test:{}",
            label(-1), labels(&additions), labels(&exclusions));
        let (old, new) = if gap { (0, width) } else { (width, 0) };
        let changes = [Transition { at: instant(0), offset: new }];
        let zone = Zone::new("Test", "1", old, &changes).unwrap();
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile_in(zone, LITERAL_CLOCK).unwrap();
        let inverse = |n: i64| {
            let local = n * step;
            [local-i64::from(old),local-i64::from(new)].into_iter().filter(move |&u|
                u + i64::from(if u < 0 { old } else { new }) == local)
        };
        let removed: Vec<_> = exclusions.into_iter().flat_map(inverse).collect();
        // The gap can skip at most width nominal seconds, even at step one.
        let groups = (-1..count as i64+i64::from(width)).map(|n| inverse(n).collect::<Vec<_>>());
        let mut full: Vec<_> = groups.filter(|g| !g.is_empty()).take(count).flatten()
            .chain(additions.into_iter().flat_map(inverse))
            .filter(|u| !removed.contains(u))
            .map(instant).collect();
        full.sort_unstable();
        full.dedup();
        let window = instant(lo)..instant(lo+span);
        for cursor in [instant(lo), instant(lo+span), instant(0)].into_iter().chain(full.iter().copied()) {
            let expected = full.iter().find(|&&t| t > cursor).copied().map_or(Next::Exhausted, Next::At);
            prop_assert_eq!(plan.next(cursor, 10000), Ok(expected));
            prop_assert_eq!(plan.matches(cursor, 10000), Ok(full.contains(&cursor)));
        }
        full.retain(|t| window.contains(t));
        let limits = Limits {items, work: 10000};
        let mut page = plan.between(window.clone(), limits).unwrap();
        let mut calls = 1;
        let mut rest = full.as_slice();
        loop {
            let (part, tail) = rest.split_at(items.min(rest.len()));
            prop_assert_eq!(page.items.as_slice(), part);
            if tail.is_empty() {
                prop_assert_eq!(page.more, None);
                break;
            }
            prop_assert_eq!(page.more, part.last().copied());
            calls += 1;
            page = plan.resume(window.clone(), page.more.unwrap(), limits).unwrap();
            rest = tail;
        }
        prop_assert_eq!(calls, full.len().div_ceil(items).max(1));
    }
}

proptest! {
    #![proptest_config(config())]

    // Enumerate the ordered period, testing positions by the counts on
    // either side. Force signed aliases of DTSTART so COUNT must advance
    // only once for the first slot, even when both signs name it.
    #[test]
    fn signed_position_collection(
        width in 1i16..=60,
        mut positions in prop::collection::vec(prop_oneof![-366i16..=-1, 1i16..=366], 0..90),
        count in 1usize..=32,
    ) {
        positions.extend([1, -width, 1]);
        let selected: Vec<_> = (0..width)
            .filter(|&i| positions.contains(&(i + 1)) || positions.contains(&(i - width)))
            .collect();
        let expected: Vec<_> = (0..count).map(|i| {
            let minute = (i / selected.len()) as i64;
            let second = i64::from(selected[i % selected.len()]);
            Instant::from_unix(60 * minute + second).unwrap()
        }).collect();
        let seconds = (0..width).rev().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
        let ps = positions.iter().map(i16::to_string).collect::<Vec<_>>().join(",");
        let source = format!("DTSTART:19700101T000000Z\nRRULE:FREQ=MINUTELY;BYSECOND={seconds};BYSETPOS={ps};COUNT={count}");
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile().unwrap();
        let page = plan.between(expected[0]..Instant::from_unix(3600).unwrap(), Limits::default()).unwrap();
        prop_assert_eq!(page.items.as_slice(), expected.as_slice());
        prop_assert_eq!(page.more, None);
        prop_assert_eq!(plan.next(expected[count - 1], 10_000), Ok(Next::Exhausted));
    }
}

proptest! {
    #![proptest_config(config())]

    // Ranked.relocate: every frequency here divides a civil day. With
    // interval one the target period has a matching period on day zero.
    #[test]
    fn relocate_positioned_clock(
        day in prop_oneof![8 => 0u64..3_652_059, 1 => Just(3_652_058), 1 => Just(0)],
        freq in 0usize..4,
        hour in 0u32..24, minute in 0u32..60, second in 0u32..60,
        extra in 1i16..=366, mask in 0u8..8,
    ) {
        use chrono::{Datelike, Days, NaiveDate};
        let epoch = NaiveDate::from_ymd_opt(1, 1, 1).unwrap();
        let date = epoch + Days::new(day);
        let (name, width) = [("SECONDLY",1), ("MINUTELY",60), ("HOURLY",3600), ("DAILY",86400)][freq];
        let at = i64::from(hour * 3600 + minute * 60 + second);
        let start = at / width * width;
        let rule = format!("DTSTART:00010101T000000Z\nRRULE:FREQ={name};BYHOUR={hour},0,23;BYMINUTE={minute},0,59;BYSECOND={second},0,59;BYSETPOS=1,-1,{extra},-{extra}");
        let mut original = rule.clone();
        let mut keep = true;
        if mask & 1 != 0 {
            original.push_str(";BYDAY=MO,TH");
            keep &= matches!(date.weekday(), chrono::Weekday::Mon | chrono::Weekday::Thu);
        }
        if mask & 2 != 0 {
            original.push_str(";BYMONTHDAY=1,-1");
            keep &= date.day() == 1 || date.succ_opt().unwrap().day() == 1;
        }
        if mask & 4 != 0 {
            original.push_str(";BYMONTH=1,2,12");
            keep &= matches!(date.month(), 1 | 2 | 12);
        }
        let query = |source: &str, d: NaiveDate| {
            let midnight = d.and_hms_opt(0,0,0).unwrap().and_utc().timestamp();
            let instant = |offset| Instant::from_unix(midnight + offset).unwrap();
            let schedule = Schedule::parse(source).unwrap();
            let plan = schedule.compile().unwrap();
            // The exclusive end of the civil era has no Instant.
            let final_second = day == 3_652_058 && d == date && start + width == 86400;
            let upper = start + width - i64::from(final_second);
            let page = plan.between(instant(start)..instant(upper), Limits::default()).unwrap();
            assert!(page.more.is_none());
            let mut offsets = page.items.into_iter().map(|t| t.unix_seconds() - midnight).collect::<Vec<_>>();
            if final_second && plan.matches(instant(86399), 100).unwrap() {
                offsets.push(86399);
            }
            offsets
        };
        let mut expected = query(&rule, epoch);
        if !keep { expected.clear(); }
        prop_assert_eq!(query(&original, date), expected, "day {} rule {}", day, original);
    }
}

proptest! {
    #![proptest_config(config())]
    #[test]
    fn selector_normalization(order in any::<[u16; 12]>(), count in 2..=12u32) {
        // January 1, 2024 was a Monday of week 1. Keep DTSTART at the
        // first rank so changes to list order cannot desynchronize it.
        let fields = [
            ("BYMONTH", "1,2,12"),
            ("BYMONTHDAY", "-1,1,2,29,31"),
            ("BYYEARDAY", "-1,1,2,60,365,366"),
            ("BYWEEKNO", "-1,1,9,52,53"),
            ("BYDAY", "MO,TU,WE,TH,FR,SA,SU"),
            ("BYHOUR", "0,1,23"),
            ("BYMINUTE", "0,30,59"),
            ("BYSECOND", "0,1,59"),
            ("BYSETPOS", "-2,-1,1,2,30"),
        ];
        let make = |shuffle: bool| {
            let mut text = format!("DTSTART:20240101T000000Z\nRRULE:FREQ=YEARLY;COUNT={count}");
            for (i, (name, values)) in fields.iter().enumerate() {
                let mut list: Vec<_> = values.split(',').collect();
                if shuffle {
                    list.extend_from_within(..);
                    for j in (1..list.len()).rev() {
                        list.swap(j, usize::from(order[(i+j)%order.len()]) % (j+1));
                    }
                }
                text.push_str(&format!(";{name}={}", list.join(",")));
            }
            text.push_str("\nEXDATE:20240101T000000Z\nRDATE:20240101T000002Z");
            text
        };
        let start = Instant::from_unix(1_704_067_200).unwrap();
        let end = Instant::from_unix(1_893_456_000).unwrap();
        let evaluate = |text: &str| {
            let schedule = Schedule::parse(text).unwrap();
            assert_eq!(schedule.source(), text);
            let plan = schedule.compile().unwrap();
            let page = plan.between(start..end, Limits { items: 32, work: 100_000 }).unwrap();
            assert!(page.more.is_none());
            (page.items, plan.next(start, 100_000).unwrap())
        };
        let expected = evaluate(&make(false));
        prop_assert!(expected.0.len() >= 2);
        prop_assert_eq!(evaluate(&make(true)), expected);
    }
}

#[test]
fn date_list_first_error() {
    for (part, valid, bad, errors) in [
        (
            "BYMONTH",
            "12,01,12",
            ["", "-1", "13"],
            [
                Reason::SelectorRange,
                Reason::SelectorSyntax,
                Reason::SelectorRange,
            ],
        ),
        (
            "BYMONTHDAY",
            "-31,+01,1",
            ["", "001", "-32"],
            [
                Reason::SelectorRange,
                Reason::SelectorSyntax,
                Reason::SelectorRange,
            ],
        ),
        (
            "BYWEEKNO",
            "53,-01,+53",
            ["", "--1", "54"],
            [
                Reason::SelectorRange,
                Reason::SelectorSyntax,
                Reason::SelectorRange,
            ],
        ),
        (
            "BYYEARDAY",
            "-366,+001,1",
            ["", "0001", "367"],
            [
                Reason::OrdinalRange,
                Reason::OrdinalSyntax,
                Reason::OrdinalRange,
            ],
        ),
        (
            "BYSETPOS",
            "366,-1,+366",
            ["", "++1", "-367"],
            [
                Reason::OrdinalRange,
                Reason::OrdinalSyntax,
                Reason::OrdinalRange,
            ],
        ),
        (
            "BYDAY",
            "-53su,+01Mo,MO",
            ["", "001MO", "0TU"],
            [
                Reason::Weekday,
                Reason::SelectorSyntax,
                Reason::SelectorRange,
            ],
        ),
    ] {
        let parse = |value: &str| RRule::parse(&format!("FREQ=YEARLY;BYHOUR=0;{part}={value}"));
        parse(valid).unwrap();
        for (first, message) in bad.into_iter().zip(errors) {
            for last in bad {
                for value in [
                    format!("{first},{valid},{last}"),
                    format!("{valid},{first},{last}"),
                    format!("{valid},{first}"),
                ] {
                    assert_eq!(
                        parse(&value).unwrap_err(),
                        Error::Invalid(message),
                        "{part}={value}"
                    );
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(config())]
    #[test]
    fn signed_list_positions(items in prop::collection::vec((1i32..=366, any::<bool>(), any::<bool>()), 0..64)) {
        // Every day in leap year 2024 appears once. Count from either
        // end independently of the parser's signed representation.
        let mut tokens = vec![String::from("1")];
        let mut selected = [false; 366];
        selected[0] = true;
        for (n, negative, pad) in items {
            let sign = if negative { "-" } else { "+" };
            let digits = if pad {format!("{n:03}")} else {n.to_string()};
            tokens.push(format!("{sign}{digits}"));
            selected[if negative {366-n} else {n-1} as usize] = true;
        }
        let start = Instant::from_unix(1_704_067_200).unwrap();
        let end = Instant::from_unix(1_735_689_600).unwrap();
        let expected: Vec<_> = selected.iter().enumerate().filter(|(_,hit)| **hit)
            .map(|(i,_)| Instant::from_unix(1_704_067_200 + 86400*i as i64).unwrap()).collect();
        for selector in ["BYYEARDAY", "BYDAY=MO,TU,WE,TH,FR,SA,SU;BYSETPOS"] {
            let text = format!("DTSTART:20240101T000000Z\nRRULE:FREQ=YEARLY;{selector}={}",tokens.join(","));
            let schedule = Schedule::parse(&text).unwrap();
            let plan = schedule.compile().unwrap();
            let page = plan.between(start..end, Limits {items:366, work:10000}).unwrap();
            prop_assert_eq!(&page.items, &expected);
            prop_assert!(page.more.is_none());
        }
    }
}

#[test]
fn rule_part_failure_order() {
    use Error::{Invalid, Unsupported};
    let fields = [
        (
            "FREQ",
            "YEARLY",
            "WEEKLY",
            "BAD",
            Invalid(Reason::Frequency),
        ),
        ("INTERVAL", "1", "2", "0", Invalid(Reason::PositiveInteger)),
        ("COUNT", "3", "4", "-1", Invalid(Reason::PositiveInteger)),
        (
            "UNTIL",
            "20250101",
            "20260101",
            "X",
            Invalid(Reason::DateTimeSyntax),
        ),
        ("BYMONTH", "1", "3", "13", Invalid(Reason::SelectorRange)),
        ("BYMONTHDAY", "2", "-5", "0", Invalid(Reason::SelectorRange)),
        ("BYDAY", "MO", "SU", "XY", Invalid(Reason::Weekday)),
        ("BYHOUR", "2", "23", "24", Invalid(Reason::ClockRange)),
        ("BYMINUTE", "0", "59", "60", Invalid(Reason::ClockRange)),
        ("BYSECOND", "1", "2", "60", Unsupported(Reason::LeapSecond)),
        (
            "BYYEARDAY",
            "-1",
            "366",
            "367",
            Invalid(Reason::OrdinalRange),
        ),
        ("BYWEEKNO", "2", "52", "54", Invalid(Reason::SelectorRange)),
        ("BYSETPOS", "3", "10", "0", Invalid(Reason::OrdinalRange)),
        ("WKST", "TU", "FR", "1MO", Invalid(Reason::WeekStart)),
    ];
    let all = fields
        .iter()
        .map(|(k, v, ..)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(";");
    // Even when a semantic conflict is waiting, syntax must complete first.
    assert_eq!(
        RRule::parse(&all).unwrap_err(),
        Invalid(Reason::CountWithUntil)
    );
    for (name, _, second, bad, expected) in fields {
        let key = name.to_ascii_lowercase();
        for (value, error) in [
            (second, Invalid(Reason::DuplicateRulePart)),
            (bad, expected),
            ("", Invalid(Reason::EmptyRulePart)),
        ] {
            let text = format!("{all};{key}={value};UNKNOWN=x");
            assert_eq!(RRule::parse(&text).unwrap_err(), error, "{text}");
        }
    }
}

proptest! {
    #![proptest_config(config())]
    #[test]
    fn rule_part_permutation(order in any::<[u16;13]>(), count in any::<bool>()) {
        // Use different clock values to detect accidental field swaps.
        let bound = if count { "COUNT=3" } else { "UNTIL=20260101T040506Z" };
        let mut fields = [
            "FREQ=YEARLY", "INTERVAL=1", bound, "WKST=MO", "BYMONTH=1",
            "BYMONTHDAY=1,2,3,4,5,6,7", "BYWEEKNO=1,2", "BYYEARDAY=1,2,3,4,5,6,7",
            "BYDAY=MO,TU,WE,TH,FR,SA,SU", "BYHOUR=4", "BYMINUTE=5", "BYSECOND=6", "BYSETPOS=1",
        ];
        let evaluate = |text: &str| {
            let s = Schedule::parse(&format!("DTSTART:20240101T040506Z\nRRULE:{text}")).unwrap();
            assert_eq!(s.rule().unwrap().source(), text);
            let plan = s.compile().unwrap();
            plan.between("20240101T000000Z".parse::<Instant>().unwrap().."20300101T000000Z".parse().unwrap(), Limits::default()).unwrap().items
        };
        let expected = evaluate(&fields.join(";"));
        prop_assert_eq!(expected.len(),3);
        for i in (1..fields.len()).rev() {
            fields.swap(i,usize::from(order[i])%(i+1));
        }
        let text = fields.join(";").to_ascii_lowercase();
        prop_assert_eq!(evaluate(&text),expected);
    }
}

#[test]
fn rule_part_decoder_failures_reach_public_parser() {
    use Error::{Invalid, Unsupported};
    // A later invalid token must not mask an earlier decoder error.
    // The second '=' belongs to the value. Lists fail at their first bad item.
    for (part, error) in [
        ("freq=daily=x", Invalid(Reason::Frequency)),
        ("interval=1=x", Invalid(Reason::PositiveInteger)),
        ("count=2147483648", Invalid(Reason::PositiveInteger)),
        ("until=20240230t010203z", Invalid(Reason::DateOrTime)),
        ("wkst=xx", Invalid(Reason::Weekday)),
        ("bymonth=1,2=,13", Invalid(Reason::SelectorSyntax)),
        ("bymonthday=-1,32,x", Invalid(Reason::SelectorRange)),
        ("byday=mo,0tu,xx", Invalid(Reason::SelectorRange)),
        ("byweekno=-1,54,x", Invalid(Reason::SelectorRange)),
        ("byyearday=1,=,367", Invalid(Reason::OrdinalSyntax)),
        ("bysetpos=-2,0,x", Invalid(Reason::OrdinalRange)),
        ("byhour=0,24,x", Invalid(Reason::ClockRange)),
        ("byminute=1,2=,60", Invalid(Reason::ClockSyntax)),
        ("bysecond=2,60,x", Unsupported(Reason::LeapSecond)),
    ] {
        let rule = format!("{part};unknown=x");
        assert_eq!(RRule::parse(&rule).unwrap_err(), error, "{rule}");
        let schedule = format!("DTSTART:20240101T000000Z\nRRULE:{rule}");
        assert_eq!(Schedule::parse(&schedule).unwrap_err(), error, "{rule}");
    }
    // DATE permits the leap-second token but still validates later items.
    let date = "DTSTART;VALUE=DATE:20240101\nRRULE:bysecond=2,60,x;unknown=x";
    assert_eq!(
        Schedule::parse(date).unwrap_err(),
        Invalid(Reason::ClockSyntax)
    );
}

#[test]
fn rule_part_scan_horizon() {
    use Error::{InputLimit, Invalid, Unsupported};
    let prefix = "FREQ=YEARLY;COUNT=1;UNTIL=20270101;INTERVAL=2;WKST=SU;BYMONTH=1;BYMONTHDAY=1;BYDAY=MO;BYHOUR=1;BYMINUTE=2;BYSECOND=3;BYWEEKNO=1;BYYEARDAY=1;BYSETPOS=1";
    assert_eq!(prefix.split(';').count(), 14);
    for (token, expected) in [
        ("freq=daily", Invalid(Reason::DuplicateRulePart)),
        ("bysecond=60", Unsupported(Reason::LeapSecond)),
        ("new=x", Unsupported(Reason::RulePart)),
        ("", Invalid(Reason::RulePart)),
    ] {
        let mut text = format!("{prefix};{token};");
        // Maximal ASCII suffix with empty tokens cannot mask the first failure.
        text.push_str(&";".repeat(65536 - text.len()));
        assert_eq!(RRule::parse(&text).unwrap_err(), expected);
        // The global checks precede every decoded-token decision.
        text.truncate(65534);
        text.push('é');
        assert_eq!(
            RRule::parse(&text).unwrap_err(),
            Invalid(Reason::NonAsciiRule)
        );
        text.push(';');
        assert_eq!(RRule::parse(&text).unwrap_err(), InputLimit);
    }
}

// Construct the expected result from token identities before rendering text.
// The valid subset has no cross-field conflicts, so only FREQ is required.
#[test]
fn rule_part_raw_scan() {
    use Error::{Invalid, Unsupported};
    let tokens = [
        ("fReQ=dAiLy", Ok(1u8)),
        ("FREQ=weekly", Ok(1)),
        ("count=1", Ok(2)),
        ("COUNT=2", Ok(2)),
        ("wkst=mo", Ok(4)),
        ("byhour=2,1", Ok(8)),
        ("", Err(Invalid(Reason::RulePart))),
        ("COUNT", Err(Invalid(Reason::RulePart))),
        ("=1", Err(Invalid(Reason::EmptyRulePart))),
        ("=", Err(Invalid(Reason::EmptyRulePart))),
        ("count=", Err(Invalid(Reason::EmptyRulePart))),
        ("count=1=2", Err(Invalid(Reason::PositiveInteger))),
        ("byhour=1,,2", Err(Invalid(Reason::ClockRange))),
        ("wkst=mo=", Err(Invalid(Reason::WeekStart))),
        ("freq=daily=", Err(Invalid(Reason::Frequency))),
        ("x==", Err(Unsupported(Reason::RulePart))),
    ];
    for mut code in 0..tokens.len().pow(4) {
        let parts: [_; 4] = std::array::from_fn(|_| {
            let item = &tokens[code % tokens.len()];
            code /= tokens.len();
            item
        });
        let text = parts.map(|(s, _)| *s).join(";");
        let mut seen = 0;
        let mut expected = Err(Invalid(Reason::MissingFrequency));
        // One separator at the end adds no part.
        let read = match parts {
            [.., ("", _)] => &parts[..3],
            _ => &parts[..],
        };
        for (_, parsed) in read {
            match parsed {
                Err(e) => {
                    expected = Err(e.clone());
                    break;
                }
                Ok(bit) if seen & bit != 0 => {
                    expected = Err(Invalid(Reason::DuplicateRulePart));
                    break;
                }
                Ok(bit) => {
                    seen |= bit;
                    if *bit == 1 {
                        expected = Ok(());
                    }
                }
            }
        }
        let actual = RRule::parse(&text).map(|r| assert_eq!(r.source(), text));
        assert_eq!(actual, expected, "{text}");
    }
}

#[test]
fn weekly_start_positions() {
    // 2024-01-01 is Monday. Count from WKST, even when the first
    // week contains dates in December. DATE ignores the hour list.
    let names = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
    for (wkst, name) in names.iter().enumerate() {
        for day in 0..7 {
            let offset = (day + 7 - wkst) % 7;
            for (anchor, width, hour) in [
                (format!("DTSTART;VALUE=DATE:202401{:02}", day + 1), 1, 0),
                (format!("DTSTART:202401{:02}T090000Z", day + 1), 2, 0),
                (format!("DTSTART:202401{:02}T170000Z", day + 1), 2, 1),
            ] {
                let rank = (offset * width + hour) as i32;
                for pos in (-15..0).chain(1..=15) {
                    let rule = format!("FREQ=WEEKLY;INTERVAL=2;WKST={name};BYDAY=SU,WE,MO,FR,TH,SA,TU,MO;BYHOUR=17,9,17;BYSETPOS={pos}");
                    let text = format!("RRULE:{rule}\n{anchor}");
                    let expected = pos == rank + 1 || pos == rank - (7 * width) as i32;
                    match Schedule::parse(&text) {
                        Ok(s) => {
                            assert!(expected, "{text}");
                            assert_eq!(s.rule().unwrap().source(), rule);
                        }
                        Err(Error::Unsynchronized) => {
                            assert!(!expected, "{text}")
                        }
                        other => panic!("{text} {other:?}"),
                    }
                }
            }
        }
    }
}

#[test]
fn parsed_position_queries() {
    // The eight daily slots are 08/18 × 00/30 × 00/59. The seed is
    // second in the complete period. Positions 2 and -2 select two hits.
    let instant = |t| Instant::from_unix(t).unwrap();
    let hits = [28859, 66600, 115259, 153000, 201659, 239400];
    let extras = [28859, 43200, 43200, 259200];
    let exclusions = [28859, 115259];
    let window = instant(0)..instant(345600);
    for (i, &last) in hits.iter().enumerate() {
        let day = i / 2 + 1;
        let clock = if i % 2 == 0 { "080059" } else { "183000" };
        for bound in [
            format!("COUNT={}", i + 1),
            format!("UNTIL=197001{day:02}T{clock}Z"),
        ] {
            let text = format!("DTSTART:19700101T080059Z\nRRULE:FREQ=DAILY;BYHOUR=18,8,8;BYMINUTE=30,0;BYSECOND=59,0,59;BYSETPOS=-2,2,2;{bound}\nRDATE:19700101T080059Z,19700101T120000Z,19700101T120000Z,19700104T000000Z\nEXDATE:19700101T080059Z,19700102T080059Z");
            let schedule = Schedule::parse(&text).unwrap();
            let plan = schedule.compile().unwrap();
            let expected: Vec<_> = hits[..=i]
                .iter()
                .copied()
                .chain(extras)
                .filter(|x| !exclusions.contains(x))
                .map(instant)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            for t in hits
                .into_iter()
                .chain(extras)
                .chain([0, last - 1, last + 1])
            {
                let cursor = instant(t);
                assert_eq!(
                    plan.matches(cursor, 10000).unwrap(),
                    expected.contains(&cursor),
                    "{text}"
                );
                let next = expected
                    .iter()
                    .copied()
                    .find(|x| *x > cursor)
                    .map_or(Next::Exhausted, Next::At);
                assert_eq!(plan.next(cursor, 10000).unwrap(), next, "{text}");
            }
            for items in 1..=3 {
                let limits = Limits { items, work: 10000 };
                let mut page = plan.between(window.clone(), limits).unwrap();
                let mut seen = Vec::new();
                loop {
                    seen.extend(page.items);
                    assert!(expected.starts_with(&seen), "{text}");
                    let Some(cursor) = page.more else { break };
                    assert_eq!(seen.last(), Some(&cursor));
                    page = plan.resume(window.clone(), cursor, limits).unwrap();
                    assert!(!page.items.is_empty());
                }
                assert_eq!(seen, expected, "{text}");
            }
        }
    }
}

#[test]
fn parsed_overlap_retry() {
    // At UTC midnight the offset drops from +01:00 to zero.
    // 00:15 maps to -2700 and 900. 00:45 maps to -900 and 2700.
    // One local label consumes one COUNT even when it has two images.
    let at = |s| Instant::from_unix(s).unwrap();
    let changes = [Transition {
        at: at(0),
        offset: 0,
    }];
    let zone = Zone::new("Test", "fold", 3600, &changes).unwrap();
    for (bound, expected) in [
        ("COUNT=2", vec![-2700, -900, 900, 2700, 7200]),
        ("UNTIL=19700101T001500Z", vec![-2700, -900, 900, 7200]),
    ] {
        let source = format!("DTSTART;TZID=Test:19700101T001500\nRRULE:FREQ=HOURLY;BYMINUTE=45,15,45;BYSETPOS=-1,1;{bound}\nRDATE;TZID=Test:19700101T020000,19700101T003000\nEXDATE;TZID=Test:19700101T003000");
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
        let window = at(-3600)..at(10800);
        let mut cursor = None;
        let mut remaining = expected.as_slice();
        for size in [1, 2, 3] {
            let request = |work| {
                let limits = Limits { items: size, work };
                match cursor {
                    None => plan.between(window.clone(), limits),
                    Some(last) => plan.resume(window.clone(), last, limits),
                }
            };
            assert_eq!(request(0), Err(Error::BudgetExceeded));
            let page = request(1000).unwrap();
            let (head, tail) = remaining.split_at(size.min(remaining.len()));
            assert_eq!(page.items, head.iter().copied().map(at).collect::<Vec<_>>());
            cursor = if tail.is_empty() {
                None
            } else {
                page.items.last().copied()
            };
            assert_eq!(page.more, cursor);
            remaining = tail;
        }
        assert!(remaining.is_empty());
        for t in [-2700, -1800, -900, 900, 1800, 2700, 4500, 7200] {
            assert_eq!(plan.matches(at(t), 1000), Ok(expected.contains(&t)));
            let next = expected
                .iter()
                .copied()
                .find(|&n| n > t)
                .map_or(Next::Exhausted, |n| Next::At(at(n)));
            assert_eq!(plan.next(at(t), 1000), Ok(next));
        }
    }
}

proptest! {
    #![proptest_config(config())]
    #[test]
    fn positioned_month_work(year in 1900i32..2100, months in 1usize..=12,
        extra in prop::collection::vec(prop_oneof![-6i32..0, 1i32..7], 0..10)) {
        // Position four synchronizes January 31. Short months can have
        // no selected candidates. One unit covers even those visits.
        let mut positions = vec![4];
        positions.extend(extra);
        let ps = positions.iter().map(i32::to_string).collect::<Vec<_>>().join(",");
        let text = format!("DTSTART:{year}0131T000000Z\nRRULE:FREQ=MONTHLY;COUNT=100;BYMONTHDAY=31,30,28,29,28;BYSETPOS={ps}");
        let schedule = Schedule::parse(&text).unwrap();
        let plan = schedule.compile().unwrap();
        let tick = |y, m, d| format!("{y}{m:02}{d:02}T000000Z").parse::<Instant>().unwrap();
        let end = if months == 12 { tick(year+1,1,1) } else { tick(year,months as u32 + 1,1) };
        let window = tick(year,1,1)..end;
        let mut expected = Vec::new();
        let mut cost = 0;
        for m in 1..=months as u32 {
            let days: Vec<_> = (28..=31).filter(|&d| chrono::NaiveDate::from_ymd_opt(year,m,d).is_some()).collect();
            let mut selected = 0;
            for (i,d) in days.iter().enumerate() {
                let forward = i as i32 + 1;
                let backward = i as i32 - days.len() as i32;
                if positions.contains(&forward) || positions.contains(&backward) {
                    selected += 1;
                    if m != 1 || *d == 31 {
                        expected.push(tick(year,m,*d));
                    }
                }
            }
            cost += selected.max(1);
        }
        let page = |work| plan.between(window.clone(), Limits { items: 100, work });
        let result = page(cost).unwrap();
        for work in 0..cost {
            let short = page(work);
            prop_assert!(short == Err(Error::BudgetExceeded) || short.as_ref() == Ok(&result));
        }
        prop_assert_eq!(result.items, expected);
        prop_assert_eq!(result.more, None);
    }
}

// Every month boundary in the supported era, with an independent ordinal
// for the query tick. A stale seek into the previous period costs a second
// visit and fails the one-unit budget, even if membership would agree.
#[test]
fn calendar_seek_every_month() {
    use chrono::NaiveDate;
    let monthly = Schedule::parse("DTSTART:00010101T000000Z\nRRULE:FREQ=MONTHLY").unwrap();
    let yearly = Schedule::parse("DTSTART:00010101T000000Z\nRRULE:FREQ=YEARLY").unwrap();
    let m = monthly.compile().unwrap();
    let y = yearly.compile().unwrap();
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    for year in 1..=9999 {
        for month in 1..=12 {
            let start = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
            let tick = (start - epoch).num_seconds();
            let at = Instant::from_unix(tick).unwrap();
            assert_eq!(m.matches(at, 1), Ok(true), "{start}");
            if month == 1 {
                assert_eq!(y.matches(at, 1), Ok(true), "{start}");
            }
            if year > 1 || month > 1 {
                let before = Instant::from_unix(tick - 1).unwrap();
                assert_eq!(m.matches(before, 1), Ok(false), "before {start}");
                if month == 1 {
                    assert_eq!(y.matches(before, 1), Ok(false), "before {start}");
                }
            }
        }
    }
}

// Render a fragment from its decoded parts, so the expected result never
// passes through a reader. Every layout must denote the same schedule.
proptest! {
    #![proptest_config(config())]
    #[test]
    fn fragment_layout(
        name in "[A-Za-z/_:;, é-]{1,12}",
        days in 1usize..5,
        quote in any::<[bool; 3]>(),
        layout in prop::collection::vec((any::<bool>(), 0usize..3, prop::collection::vec((1usize..30, 0u8..4), 0..6)), 4),
    ) {
        let special = name.contains([':', ';', ',']);
        let zone = |i: usize| if special || quote[i] { format!("\"{name}\"") } else { name.clone() };
        let rule = format!("FREQ=DAILY;COUNT={days}");
        let lines = [
            format!("DTSTART;TZID={}:20240101T090000", zone(0)),
            format!("RDATE;TZID={}:20240201T090000", zone(1)),
            format!("RRULE:{rule}"),
            format!("EXDATE;TZID={}:20240101T090000", zone(2)),
        ];
        let mut text = String::new();
        for (line, (crlf, blanks, folds)) in lines.iter().zip(layout) {
            for (i, c) in line.chars().enumerate() {
                // A fold can fall between any two characters.
                for &(at, kind) in &folds {
                    if at == i {
                        text.push_str(["\r\n ", "\r\n\t", "\n ", "\n\t"][usize::from(kind)]);
                    }
                }
                text.push(c);
            }
            text.push_str(&(if crlf { "\r\n" } else { "\n" }).repeat(blanks + 1));
        }
        let schedule = Schedule::parse(&text).unwrap();
        prop_assert_eq!(schedule.source(), &text);
        prop_assert_eq!(schedule.basis(), &Basis::Zoned(name.clone()));
        prop_assert_eq!(schedule.rule().unwrap().source(), rule);
        let zone = Zone::new(&name, "1", 0, &[]).unwrap();
        let plan = schedule.compile_in(zone, LITERAL_CLOCK).unwrap();
        let start = Instant::from_unix(1_704_067_200).unwrap();
        let end = Instant::from_unix(1_735_689_600).unwrap();
        let expected: Vec<_> = (1..days as i64)
            .chain([31])
            .map(|d| Instant::from_unix(1_704_099_600 + 86400 * d).unwrap())
            .collect();
        prop_assert_eq!(plan.between(start..end, Limits::default()).unwrap().items, expected);
    }
}

/// Whatever a public constructor accepts, `source` must parse back to an
/// equal schedule. `Schedule` has no `PartialEq`, so compare every field
/// through `Debug`.
fn round_trip(built: Result<Schedule, Error>) -> Result<(), TestCaseError> {
    if let Ok(schedule) = built {
        let again = Schedule::parse(schedule.source());
        prop_assert!(again.is_ok(), "{:?}", again.err());
        prop_assert_eq!(format!("{:?}", again.unwrap()), format!("{schedule:?}"));
    }
    Ok(())
}

/// Rule text, padded at times to lengths around the fragment limit.
fn any_rule() -> impl Strategy<Value = String> {
    let frequency = prop::sample::select(vec![
        "SECONDLY", "MINUTELY", "HOURLY", "DAILY", "WEEKLY", "MONTHLY", "YEARLY",
    ]);
    let part = prop::sample::select(vec![
        "INTERVAL=2",
        "COUNT=3",
        "UNTIL=20300101",
        "UNTIL=20300101T000000",
        "UNTIL=20300101T000000Z",
        "BYHOUR=9",
        "BYMINUTE=30",
        "BYSECOND=15",
        "BYDAY=MO,TU",
        "BYMONTH=1,3",
        "BYMONTHDAY=1,-1",
        "BYSETPOS=1",
        "WKST=SU",
    ]);
    let padding = prop_oneof![8 => Just(0usize), 2 => 65_400usize..65_520];
    (
        frequency,
        prop::collection::vec(part, 0..4),
        padding,
        any::<bool>(),
    )
        .prop_map(|(frequency, parts, padding, lower)| {
            let mut text = format!("FREQ={frequency}");
            for part in parts {
                text.push(';');
                text.push_str(part);
            }
            if padding > 0 {
                text.push_str(";INTERVAL=");
                text.push_str(&"0".repeat(padding));
                text.push('1');
            }
            if lower {
                text.make_ascii_lowercase();
            }
            text
        })
}

/// A rule as a caller can hold one: parsed alone, or taken from a DATE
/// schedule, which binds it differently.
fn any_bound_rule() -> impl Strategy<Value = Option<RRule>> {
    (any_rule(), any::<bool>()).prop_map(|(text, from_date)| {
        if from_date {
            let source = format!("DTSTART;VALUE=DATE:20240101\nRRULE:{text}");
            Schedule::parse(&source).ok()?.rule().cloned()
        } else {
            RRule::parse(&text).ok()
        }
    })
}

fn any_start() -> impl Strategy<Value = Instant> {
    prop_oneof![
        Just("20240101T000000Z".parse().unwrap()),
        Just("00010101T000000Z".parse().unwrap()),
        Just("99991231T235959Z".parse().unwrap()),
        (-62_135_596_800i64..=253_402_300_799).prop_map(|s| Instant::from_unix(s).unwrap()),
    ]
}

proptest! {
    #![proptest_config(config())]

    // The public constructors are parse, from_rule, from_local and Default.
    #[test]
    fn default_and_from_rule_round_trip(start in any_start(), rule in any_bound_rule()) {
        round_trip(Ok(Schedule::default()))?;
        if let Some(rule) = rule {
            round_trip(Schedule::from_rule(start, rule))?;
        }
    }

    #[test]
    fn from_local_round_trip(
        start in any_start(),
        tzid in prop_oneof!["[A-Za-z0-9/_+=. -]{1,32}", "\\PC{0,32}", "Z{65400,65540}"],
        rule in any_bound_rule(),
    ) {
        let label = start.to_string();
        let digits = |a: usize, b: usize| label[a..b].parse::<u8>().unwrap();
        let start = LocalDateTime::new(
            label[..4].parse().unwrap(),
            digits(4, 6),
            digits(6, 8),
            digits(9, 11),
            digits(11, 13),
            digits(13, 15),
        )
        .unwrap();
        if let Some(rule) = rule {
            round_trip(Schedule::from_local(start, &tzid, rule))?;
        }
    }

    #[test]
    fn parse_round_trip(
        head in prop::sample::select(vec![
            "DTSTART:20240101T000000Z",
            "DTSTART:20240101T000000",
            "DTSTART;VALUE=DATE:20240101",
            "DTSTART;TZID=\"A/B\":20240101T000000",
            "DTSTART:2024\r\n 0101T000000Z",
        ]),
        rule in any_rule(),
        newline in prop::sample::select(vec!["\n", "\r\n", "\n\n"]),
    ) {
        round_trip(Schedule::parse(&format!("{head}{newline}RRULE:{rule}{newline}")))?;
    }
}
