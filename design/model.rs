//! Shared oracle for proptest and structured fuzzing. Construct the reference
//! list from Chrono dates and ordinary vector operations, never from a Plan.
use chrono::{Datelike, Days, NaiveDate};
use occura::recurrence::{Cursor, Instant, Limits, Next, Schedule};

/// The case of an input after it is checked, for what the `model` fuzz target
/// checks on top of it.
#[allow(dead_code)]
pub struct Case {
    pub source: String,
    /// Every start of the schedule, ascending, in Unix seconds.
    pub starts: Vec<i64>,
    /// The window that was asked about, and the size of its pages.
    pub window: std::ops::Range<i64>,
    pub items: usize,
}

pub fn check(input: [u8; 12]) -> Case {
    let [kind, year, month, day, step, count, horizon, plus, minus, query, width, size] = input;
    let mut first = NaiveDate::from_ymd_opt(1896 + i32::from(year), 1 + u32::from(month % 12), 1)
        .unwrap()
        + Days::new(u64::from(day % 28));
    let weekday = |d: NaiveDate| d.weekday().num_days_from_monday();
    let name = |d: NaiveDate| ["MO", "TU", "WE", "TH", "FR", "SA", "SU"][weekday(d) as usize];
    let rule = match kind % 7 {
        0 => "DAILY".to_string(),
        1 => format!("WEEKLY;BYDAY={},FR", name(first)),
        2 => "MONTHLY".to_string(),
        3 => "YEARLY".to_string(),
        4 => {
            while first.month() == (first + Days::new(1)).month() {
                first += chrono::TimeDelta::days(1)
            }
            "MONTHLY;BYMONTHDAY=-1".to_string()
        }
        5 => {
            while first.month() == (first + Days::new(7)).month() {
                first += chrono::TimeDelta::days(7)
            }
            if size & 128 == 0 {
                format!("MONTHLY;BYDAY=-1{}", name(first))
            } else {
                format!("MONTHLY;BYDAY={};BYSETPOS=-1", name(first))
            }
        }
        _ => format!("DAILY;BYDAY={},MO", name(first)),
    };
    let interval = 1 + u32::from(step % 5);
    let count = 1 + usize::from(count % 20);
    let stamp = |d: NaiveDate| d.and_hms_opt(9, 0, 0).unwrap().and_utc().timestamp();
    let text = |d: NaiveDate| d.format("%Y%m%dT090000Z").to_string();
    let offset = |n: u8| first + Days::new(u64::from(n));
    let end = offset(horizon);
    let counted = kind & 8 != 0;
    let bound = if counted {
        format!("COUNT={count}")
    } else {
        format!("UNTIL={}", text(end))
    };
    let source = format!(
        "DTSTART:{}\nRRULE:FREQ={rule};INTERVAL={interval};{bound}\nRDATE:{},{}\nEXDATE:{}",
        text(first),
        text(offset(plus)),
        text(offset(plus)),
        text(offset(minus))
    );
    // Counted cases generate complete sets by stepping candidate periods.
    let mut expected = Vec::new();
    let mut period = first;
    while if counted {
        expected.len() < count
    } else {
        // A Friday can still fit before UNTIL when the seed weekday is Sunday.
        period <= end + Days::new(if kind % 7 == 1 { 6 } else { 0 })
    } {
        let mut add = |d: NaiveDate| {
            if d >= first
                && (if counted {
                    expected.len() < count
                } else {
                    d <= end
                })
            {
                expected.push(stamp(d))
            }
        };
        match kind % 7 {
            0 | 6 => {
                if kind % 7 == 0 || weekday(period) == weekday(first) || weekday(period) == 0 {
                    add(period)
                }
                period += chrono::TimeDelta::days(interval.into());
            }
            1 => {
                let monday = period - Days::new(weekday(period).into());
                for d in 0..7 {
                    if d == weekday(first) || d == 4 {
                        add(monday + Days::new(d.into()))
                    }
                }
                period += chrono::TimeDelta::days((interval * 7).into());
            }
            _ => {
                add(period);
                let months = if kind % 7 == 3 { 12 } else { 1 } * interval;
                let next = period.with_day(1).unwrap() + chrono::Months::new(months);
                period = match kind % 7 {
                    4 | 5 => {
                        let mut last = next + chrono::Months::new(1) - Days::new(1);
                        if kind % 7 == 5 {
                            while weekday(last) != weekday(first) {
                                last -= chrono::TimeDelta::days(1)
                            }
                        }
                        last
                    }
                    _ => next.with_day(first.day()).unwrap(),
                };
            }
        }
    }
    expected.push(stamp(offset(plus)));
    expected.retain(|&t| t != stamp(offset(minus)));
    expected.sort_unstable();
    expected.dedup();
    let instant = |s| Instant::from_unix(s).unwrap();
    let schedule = Schedule::parse(&source).unwrap();
    let plan = schedule.compile().unwrap();
    let a = stamp(offset(query)) - i64::from(size % 2);
    let b = a + i64::from(width) * 86400;
    let window = instant(a)..instant(b);
    let limits = Limits {
        work: 50000,
        items: 1 + usize::from(size % 6),
    };
    let next = expected
        .iter()
        .find(|&&s| s > a)
        .map_or(Next::Exhausted, |&s| Next::At(instant(s)));
    assert_eq!(plan.next(instant(a), limits.work), Ok(next), "{source}");
    assert_eq!(
        plan.matches(instant(a), limits.work),
        Ok(expected.contains(&a)),
        "{source}"
    );
    // Pages through a stored cursor must partition the same reference list.
    let visible: Vec<_> = expected
        .iter()
        .filter(|s| (a..b).contains(s))
        .map(|&s| instant(s))
        .collect();
    let mut seen = Vec::new();
    let mut page = plan.first_page(window.clone(), limits).unwrap();
    loop {
        seen.extend(&page.items);
        assert!(visible.starts_with(&seen), "{source}");
        let Some(cursor) = page.more else { break };
        assert_eq!(page.items.len(), limits.items, "{source}");
        assert_eq!(page.items.last(), Some(&cursor.last()));
        let stored: Cursor = cursor.to_string().parse().unwrap();
        assert_eq!(stored, cursor);
        page = plan.next_page(window.clone(), &stored, limits).unwrap();
        assert!(!page.items.is_empty(), "{source}");
    }
    assert_eq!(seen, visible, "{source}");
    let mut rest = expected
        .iter()
        .copied()
        .filter(|s| (a..b).contains(s))
        .map(instant)
        .peekable();
    let mut page = plan.between(window.clone(), limits).unwrap();
    loop {
        let chunk: Vec<_> = rest.by_ref().take(limits.items).collect();
        assert_eq!(page.items, chunk, "{source}");
        if rest.peek().is_none() {
            assert_eq!(page.more, None);
            break;
        }
        assert_eq!(page.more, chunk.last().copied());
        page = plan
            .resume(window.clone(), page.more.unwrap(), limits)
            .unwrap();
    }
    Case {
        source,
        starts: expected,
        window: a..b,
        items: limits.items,
    }
}
