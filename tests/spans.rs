#![cfg(feature = "recurrence")]
//! The query of "Occurrences that overlap a window" in docs/engine.md. Every
//! expected value is one that the contract states or is derived by hand from
//! its rules and the offsets below. The properties compare the query with a
//! test of each start by `end_of`.
use occura::recurrence::cron::{Cron, CronPlan, Dialect};
use occura::recurrence::temporal::{
    Calendar, CronString, Field, Interval, Range as Span, Spec, SpecPlan,
};
use occura::recurrence::*;
use std::ops::Range;
use std::sync::Arc;

const HOUR: i32 = 3600;
const LAST: &str = "99991231T235959Z";

fn at(text: &str) -> Instant {
    text.parse().unwrap()
}
fn plus(t: Instant, seconds: i64) -> Instant {
    Instant::from_unix(t.unix_seconds() + seconds).unwrap()
}
/// A time on January 2, 2024 such as "095959.2".
fn on_the_second(clock: &str) -> QueryTime {
    let (whole, tenths) = clock.split_once('.').unwrap_or((clock, "0"));
    let t = at(&format!("20240102T{whole}Z"));
    let tenths: u32 = tenths.parse().unwrap();
    QueryTime::from_unix(t.unix_seconds(), tenths * 100_000_000).unwrap()
}
fn limits(items: usize) -> Limits {
    Limits {
        items,
        ..Limits::default()
    }
}
fn schedule(text: &str) -> Schedule {
    Schedule::parse(text).expect(text)
}
fn utc(text: &str) -> Plan {
    schedule(text).compile().expect(text)
}
fn cron(text: &str) -> CronPlan {
    let cron = Cron::parse(Dialect::Posix2017, text).expect(text);
    cron.compile().unwrap()
}
fn every(seconds: u64, phase: u64) -> SpecPlan {
    let spec = Spec::new().interval(Interval::new(seconds, phase).unwrap());
    spec.unwrap().compile().unwrap()
}
fn table(name: &str, initial: i32, changes: &[(&str, i32)]) -> Zone {
    let changes: Vec<_> = changes
        .iter()
        .map(|&(t, offset)| Transition { at: at(t), offset })
        .collect();
    Zone::new(name, "hand", initial, &changes).unwrap()
}
const NEW_YORK: &str = "America/New_York";
/// New York in 2024 by hand and, with the bundled data, also from that.
fn new_york() -> Vec<Zone> {
    let changes = [
        ("20240310T070000Z", -4 * HOUR),
        ("20241103T060000Z", -5 * HOUR),
    ];
    vec![
        table(NEW_YORK, -5 * HOUR, &changes),
        #[cfg(feature = "iana")]
        IanaZone::load(NEW_YORK).unwrap().as_zone(),
    ]
}
const REJECT: Policy = Policy {
    gap: Gap::Error,
    overlap: Overlap::Error,
    ..PRE_TRANSITION
};

/// Start and end of each item, and the cursor. The key is checked here: for a
/// plan and a set it is the start.
type Found = (Vec<(Instant, Instant)>, Option<Instant>);
fn read(page: Spans) -> Found {
    let items = page.items().iter().map(|item| {
        assert_eq!(item.key(), item.start());
        (item.start(), item.end())
    });
    let more = page.more().map(|(start, key)| {
        assert_eq!(start, key);
        start
    });
    (items.collect(), more)
}
fn found(items: &[(&str, &str)], more: Option<&str>) -> Result<Found, Error> {
    let items = items.iter().map(|&(s, e)| (at(s), at(e))).collect();
    Ok((items, more.map(at)))
}

/// The two calls, on any type that has them.
trait Query {
    fn first(&self, window: Range<QueryTime>, limits: Limits) -> Result<Spans, Error>;
    fn rest(
        &self,
        window: Range<QueryTime>,
        last: (Instant, Instant),
        limits: Limits,
    ) -> Result<Spans, Error>;
    fn page(&self, window: Range<Instant>, limits: Limits) -> Result<Found, Error> {
        self.first(times(&window), limits).map(read)
    }
    fn after(&self, window: Range<Instant>, last: Instant, l: Limits) -> Result<Found, Error> {
        self.rest(times(&window), (last, last), l).map(read)
    }
    /// All items of a window, read `items` at a time.
    fn joined(&self, window: Range<Instant>, limits: Limits) -> Result<Found, Error> {
        let (mut all, mut more) = self.page(window.clone(), limits)?;
        while let Some(last) = more {
            assert_eq!(all.len() % limits.items, 0);
            assert_eq!(all.last().unwrap().0, last);
            let (items, next) = self.after(window.clone(), last, limits)?;
            assert!(!items.is_empty());
            all.extend(items);
            more = next;
        }
        Ok((all, None))
    }
}
fn times(window: &Range<Instant>) -> Range<QueryTime> {
    window.start.into()..window.end.into()
}
macro_rules! query {
    ($($plan:ty),*) => {$(
        impl Query for $plan {
            fn first(&self, window: Range<QueryTime>, limits: Limits) -> Result<Spans, Error> {
                self.overlapping(window, limits)
            }
            fn rest(
                &self,
                window: Range<QueryTime>,
                last: (Instant, Instant),
                limits: Limits,
            ) -> Result<Spans, Error> {
                self.resume_overlapping(window, last, limits)
            }
        }
    )*};
}
query!(Plan, CronPlan, SpecPlan, RecurrenceSet, Series);

/// A series without overrides, which answers as its plan does.
fn series(plan: Plan) -> Series {
    Series::builder(plan).build().unwrap()
}
fn only(member: impl Occurrences + Send + Sync + 'static) -> RecurrenceSet {
    RecurrenceSet::new().include(member)
}

/// The daily event at 09:00 from January 1, 2024 as a plan of each format and
/// as a set of each, with a length or without.
fn at_nine(length: Option<Length>) -> Vec<Box<dyn Query>> {
    let text = "DTSTART:20240102T090000Z\nRRULE:FREQ=DAILY";
    let (mut rule, mut cron, mut spec) = (utc(text), cron("0 9 * * *"), every(86_400, 32_400));
    if let Some(length) = length {
        rule = rule.lasting(length).unwrap();
        cron = cron.lasting(length).unwrap();
        spec = spec.lasting(length).unwrap();
    }
    vec![
        Box::new(rule.clone()),
        Box::new(series(rule.clone())),
        Box::new(only(series(rule.clone()))),
        Box::new(cron.clone()),
        Box::new(spec.clone()),
        Box::new(only(rule)),
        Box::new(only(cron)),
        Box::new(only(only(spec))),
    ]
}

// ---- the window table ----

/// A row of the table: the window, then whether each event meets it.
fn row(start: &str, end: &str, hour: bool, zero: bool) {
    let window = on_the_second(start)..on_the_second(end);
    let nine = "20240102T090000Z";
    for (length, end, meets) in [
        (Some(Length::exact(3600)), "20240102T100000Z", hour),
        (None, nine, zero),
    ] {
        let expected = if meets { &[(nine, end)][..] } else { &[] };
        for (i, plan) in at_nine(length).iter().enumerate() {
            let page = plan.first(window.clone(), limits(9)).map(read);
            assert_eq!(page, found(expected, None), "plan {i}, {length:?}");
        }
    }
}
macro_rules! rows {
    ($($name:ident($($value:expr),*);)*) => {
        $(#[test] fn $name() { row($($value),*) })*
    };
}
rows! {
    window_08_00_to_09_00("080000", "090000", false, false);
    window_08_00_to_09_00_01("080000", "090001", true, true);
    window_09_00_to_10_00("090000", "100000", true, true);
    window_09_00_to_09_00("090000", "090000", false, false);
    window_09_00_00_5_to_09_30("090000.5", "093000", true, false);
    window_09_30_to_09_31("093000", "093100", true, false);
    window_09_59_59_to_11_00("095959", "110000", true, false);
    window_09_59_59_2_to_09_59_59_4("095959.2", "095959.4", true, false);
    window_10_00_to_11_00("100000", "110000", false, false);
}

/// "An occurrence that ends at 10:00:00 is in progress at 09:59:59.5." A window
/// that ends inside the second of a start contains it, and one that begins
/// there does not.
#[test]
fn fractions_are_not_rounded_as_starts_are() {
    let nine = "20240102T090000Z";
    for (start, end, hour, zero) in [
        ("095959.5", "110000", true, false),
        ("080000", "090000.1", true, true),
        ("090000.1", "090000.2", true, false),
        ("085959.9", "090000", false, false),
        ("090000.5", "090000.5", false, false),
    ] {
        row(start, end, hour, zero);
    }
    // The last supported second is in a window that ends inside it.
    let text = format!("DTSTART:{LAST}");
    let last = QueryTime::from_unix(at(LAST).unix_seconds(), 1).unwrap();
    let window = at(nine).into()..last;
    let expected = found(&[(LAST, LAST)], None);
    assert_eq!(
        utc(&text).first(window.clone(), limits(1)).map(read),
        expected
    );
    assert_eq!(
        only(utc(&text)).first(window, limits(1)).map(read),
        expected
    );
    assert_eq!(
        utc(&text).page(at(nine)..at(LAST), limits(1)),
        found(&[], None)
    );
}

// ---- the examples of the contract ----

#[test]
fn an_hourly_event_of_three_and_a_half_hours() {
    let text = "DTSTART:20240101T000000Z\nDURATION:PT3H30M\nRRULE:FREQ=HOURLY";
    let length = "PT3H30M".parse().unwrap();
    let plans: [Box<dyn Query>; 4] = [
        Box::new(utc(text)),
        Box::new(cron("0 * * * *").lasting(length).unwrap()),
        Box::new(every(3600, 0).lasting(length).unwrap()),
        Box::new(only(utc(text))),
    ];
    let noon = at("20240102T120000Z")..at("20240102T130000Z");
    let half = at("20240102T123000Z")..at("20240102T130000Z");
    let [nine, ten, eleven, twelve] = [
        ("20240102T090000Z", "20240102T123000Z"),
        ("20240102T100000Z", "20240102T133000Z"),
        ("20240102T110000Z", "20240102T143000Z"),
        ("20240102T120000Z", "20240102T153000Z"),
    ];
    for plan in plans {
        assert_eq!(
            plan.page(noon.clone(), limits(9)),
            found(&[nine, ten, eleven, twelve], None)
        );
        assert_eq!(
            plan.page(noon.clone(), limits(2)),
            found(&[nine, ten], Some(ten.0))
        );
        assert_eq!(
            plan.after(noon.clone(), at(ten.0), limits(2)),
            found(&[eleven, twelve], None)
        );
        assert_eq!(
            plan.page(half.clone(), limits(9)),
            found(&[ten, eleven, twelve], None)
        );
    }
}

#[test]
fn the_overnight_event_after_the_clock_change() {
    let texts = [
        "DTEND;TZID=America/New_York:20240309T080000",
        "DURATION:PT10H",
    ];
    let window = at("20240310T120000Z")..at("20240310T123000Z");
    let expected = found(&[("20240310T030000Z", "20240310T130000Z")], None);
    for length in texts {
        let text =
            format!("DTSTART;TZID=America/New_York:20240308T220000\n{length}\nRRULE:FREQ=DAILY");
        for zone in new_york() {
            let plan = schedule(&text).compile_in(zone, PRE_TRANSITION).unwrap();
            assert_eq!(plan.page(window.clone(), limits(9)), expected);
            assert_eq!(only(plan).page(window.clone(), limits(9)), expected);
        }
    }
}

#[test]
fn an_end_after_the_last_year() {
    let plan = utc("DTSTART:99991230T230000Z\nDURATION:PT2H\nRRULE:FREQ=DAILY");
    let cron = cron("0 23 * * *").lasting(Length::exact(7200)).unwrap();
    let plans: [Box<dyn Query>; 4] = [
        Box::new(plan.clone()),
        Box::new(only(plan)),
        Box::new(cron.clone()),
        Box::new(only(cron)),
    ];
    let window = at("99991231T000000Z")..at("99991231T233000Z");
    let first = "99991230T230000Z";
    for plan in plans {
        assert_eq!(plan.page(window.clone(), limits(2)), Err(Error::OutOfRange));
        assert_eq!(
            plan.page(window.clone(), limits(1)),
            found(&[(first, "99991231T010000Z")], Some(first))
        );
        assert_eq!(
            plan.after(window.clone(), at(first), limits(1)),
            Err(Error::OutOfRange)
        );
    }
}

/// Fixed at +14:00, a day from December 31, 9999 at 05:00 ends at a label in the
/// year 10000 and at the instant December 31 15:00Z, which can be reported.
#[test]
fn an_end_label_after_the_last_year() {
    let text = "DTSTART;TZID=Test:99991231T050000\nDURATION:P1D";
    let plan = schedule(text)
        .compile_in(table("Test", 14 * HOUR, &[]), PRE_TRANSITION)
        .unwrap();
    let item = ("99991230T150000Z", "99991231T150000Z");
    let plans: [Box<dyn Query>; 2] = [Box::new(plan.clone()), Box::new(only(plan))];
    for plan in plans {
        let page = |a, b| plan.page(at(a)..at(b), limits(9));
        let evening = page("99991231T200000Z", "99991231T210000Z");
        assert_eq!(evening, found(&[], None));
        let before = page("99991231T145959Z", "99991231T210000Z");
        assert_eq!(before, found(&[item], None));
    }
}

/// The lookahead of the first page is March 11, beyond the missing March 10.
#[test]
fn a_set_fails_at_a_missing_time_before_its_lookahead() {
    let text = "DTSTART;TZID=America/New_York:20240308T023000\nRRULE:FREQ=DAILY";
    for zone in new_york() {
        let plan = schedule(text).compile_in(zone, REJECT).unwrap();
        let from = at("20240308T000000Z");
        let window = from..at("20240320T000000Z");
        let set = only(plan.clone()).exclude(utc("DTSTART:20240309T073000Z"));
        assert_eq!(set.page(window.clone(), limits(1)), Err(Error::MissingTime));
        // Without the exclusion the lookahead is March 9.
        let first = "20240308T073000Z";
        let page = found(&[(first, first)], Some(first));
        assert_eq!(only(plan.clone()).page(window.clone(), limits(1)), page);
        assert_eq!(plan.page(window.clone(), limits(1)), page);
        assert_eq!(plan.page(window, limits(2)), Err(Error::MissingTime));
        // Nothing after March 9 is searched if the window ends before the
        // first projection of the missing time, 06:30Z.
        let until = |t| from..at(t);
        let second = "20240309T073000Z";
        assert_eq!(
            plan.page(until("20240310T063000Z"), limits(9)),
            found(&[(first, first), (second, second)], None)
        );
        assert_eq!(
            plan.page(until("20240310T063001Z"), limits(9)),
            Err(Error::MissingTime)
        );
    }
}

// ---- arguments ----

/// The cursor is checked first, then the window and a page of zero, then the
/// item bound. After that an empty window costs nothing.
#[test]
fn arguments_are_checked_in_order() {
    let (a, b) = (at("20240102T000000Z"), at("20240103T000000Z"));
    let cursor = Err(Error::Invalid(Reason::Cursor));
    let range = Err(Error::Invalid(Reason::RangeOrPageSize));
    let free = |items| Limits { items, work: 0 };
    for (i, plan) in at_nine(Some(Length::exact(60))).into_iter().enumerate() {
        let rest = |window: Range<Instant>, last, items| {
            plan.rest(times(&window), last, free(items)).map(read)
        };
        // The second is a series, whose cursor can have a key of its own.
        let differs = if i == 1 { &range } else { &cursor };
        // At b, after b, and two values that differ.
        assert_eq!(rest(a..b, (b, b), 0), cursor);
        assert_eq!(rest(b..a, (b, b), 1), cursor);
        assert_eq!(&rest(a..b, (a, plus(a, 1)), 0), differs);
        assert_eq!(rest(b..a, (plus(a, 1), a), 65_537), cursor);
        // A good cursor and a bad window or page.
        let before = plus(a, -1);
        assert_eq!(rest(b..a, (before, before), 1), range);
        assert_eq!(rest(a..b, (before, before), 0), range);
        assert_eq!(rest(a..a, (before, before), 0), range);
        assert_eq!(plan.page(b..a, free(65_537)), range);
        assert_eq!(plan.page(a..b, free(0)), range);
        assert_eq!(plan.page(a..a, free(65_537)), Err(Error::InputLimit));
        assert_eq!(plan.page(a..a, free(65_536)), found(&[], None));
        assert_eq!(rest(a..a, (before, before), 1), found(&[], None));
        // The order of the two ends within one second.
        let window = on_the_second("090000.4")..on_the_second("090000.2");
        assert_eq!(plan.first(window, free(1)).map(read), range);
        // Nothing lies between the last second before b and b.
        let last = plus(b, -1);
        assert_eq!(rest(a..b, (last, last), 1), found(&[], None));
        assert_eq!(plan.page(a..b, free(1)), Err(Error::BudgetExceeded));
        // A cursor inside the second in which the window ends is before b.
        let window = times(&(a..b)).start..on_the_second("090000.5");
        let nine = at("20240102T090000Z");
        assert_eq!(
            plan.rest(window, (nine, nine), free(1)).map(read),
            found(&[], None)
        );
    }
}

/// "An earlier start is accepted, also before a", since an item can start there.
#[test]
fn a_cursor_can_lie_before_the_window() {
    let plan = utc("DTSTART:20240101T000000Z\nDURATION:P2D\nRRULE:FREQ=DAILY");
    let window = at("20240110T120000Z")..at("20240112T000000Z");
    let ninth = ("20240109T000000Z", "20240111T000000Z");
    let tenth = ("20240110T000000Z", "20240112T000000Z");
    let eleventh = ("20240111T000000Z", "20240113T000000Z");
    let after = |last| plan.after(window.clone(), at(last), limits(9));
    let all = found(&[ninth, tenth, eleventh], None);
    assert_eq!(after("00010101T000000Z"), all);
    assert_eq!(after("20240108T235959Z"), all);
    assert_eq!(after(ninth.0), found(&[tenth, eleventh], None));
    // A cursor need not be a start.
    assert_eq!(after("20240109T120000Z"), found(&[tenth, eleventh], None));
    assert_eq!(after(eleventh.0), found(&[], None));
}

// ---- the search before the window ----

/// N = 86,400 and V = 3,600. The event of November 2 at 12:00 lasts 25 hours,
/// from 16:00Z to 17:00Z, so it starts at the lower bound of the last second
/// in which it is in progress.
#[test]
fn the_longest_day_is_found_at_its_last_second() {
    let text = "DTSTART;TZID=America/New_York:20241101T120000\nDURATION:P1D\nRRULE:FREQ=DAILY";
    let event = ("20241102T160000Z", "20241103T170000Z");
    for zone in new_york() {
        let plan = schedule(text).compile_in(zone.clone(), PRE_TRANSITION);
        let noon = Cron::parse(Dialect::Vixie, "0 12 * * *").unwrap();
        let noon = noon.compile_in(zone.clone(), None).unwrap();
        let days = Calendar::daily().with(Field::Hour, &[Span::value(12)]);
        let spec = Spec::new().calendar(days.unwrap()).unwrap();
        let spec = spec.compile_in(zone, None).unwrap();
        let day = Length::nominal(1, 0);
        let plan = plan.unwrap();
        let plans: [Box<dyn Query>; 4] = [
            Box::new(plan.clone()),
            Box::new(noon.lasting(day).unwrap()),
            Box::new(spec.lasting(day).unwrap()),
            Box::new(only(plan)),
        ];
        for plan in plans {
            let second = |t| at(t)..plus(at(t), 1);
            assert_eq!(
                plan.page(second("20241103T165959Z"), limits(9)),
                found(&[event], None)
            );
            let next = ("20241103T170000Z", "20241104T170000Z");
            assert_eq!(
                plan.page(second("20241103T170000Z"), limits(9)),
                found(&[next], None)
            );
        }
    }
}

/// The span in which a rejected label fails the query begins at a − N − V + 1.
/// March 10 at 02:30 is missing, with projections 06:30Z and 07:30Z. With one
/// nominal day and V = 1 hour, 07:30Z is the bound of March 11 at 08:29:59Z.
#[test]
fn a_rejected_label_counts_from_the_lower_bound() {
    let text = "DTSTART;TZID=America/New_York:20240308T023000\nDURATION:P1D\nRRULE:FREQ=DAILY";
    let item = ("20240311T063000Z", "20240312T063000Z");
    for zone in new_york() {
        let plan = schedule(text).compile_in(zone.clone(), REJECT).unwrap();
        let cron = Cron::parse(Dialect::Posix2017, "30 2 * * *").unwrap();
        let cron = cron.compile_in(zone, Some(REJECT)).unwrap();
        let cron = cron.lasting(Length::nominal(1, 0)).unwrap();
        let plans: [Box<dyn Query>; 3] =
            [Box::new(plan.clone()), Box::new(cron), Box::new(only(plan))];
        for plan in plans {
            let from = |a: &str| plan.page(at(a)..at("20240311T093000Z"), limits(9));
            assert_eq!(from("20240311T082959Z"), Err(Error::MissingTime));
            assert_eq!(from("20240311T083000Z"), found(&[item], None));
        }
    }
}

/// With COUNT the span begins at DTSTART, when anything is searched.
#[test]
fn a_counted_rule_fails_from_its_start() {
    let text = "DTSTART;TZID=America/New_York:20240308T023000\nRRULE:FREQ=DAILY;COUNT=30";
    for zone in new_york() {
        let plan = schedule(text).compile_in(zone, REJECT).unwrap();
        let window = at("20240320T000000Z")..at("20240321T000000Z");
        assert_eq!(
            plan.page(window.clone(), limits(9)),
            Err(Error::MissingTime)
        );
        let last = at("20240320T235959Z");
        assert_eq!(
            plan.after(window.clone(), last, limits(9)),
            found(&[], None)
        );
        assert_eq!(
            plan.page(window.start..window.start, limits(9)),
            found(&[], None)
        );
    }
}

/// Of two rejected labels the first is reported, on whatever page: 02:30 is
/// missing on March 10 and 01:30 is repeated on November 3.
#[test]
fn the_first_rejected_label_is_reported() {
    let text = "DTSTART;TZID=America/New_York:20240308T013000\nRRULE:FREQ=DAILY;BYHOUR=1,2";
    for zone in new_york() {
        let plan = schedule(text).compile_in(zone, REJECT).unwrap();
        let end = at("20241130T000000Z");
        let all = plan.page(at("20240308T000000Z")..end, limits(9_999));
        assert_eq!(all, Err(Error::MissingTime));
        let all = plan.page(at("20240401T000000Z")..end, limits(9_999));
        assert_eq!(all, Err(Error::RepeatedTime));
        // March 8 and 9 give four starts and March 10 at 01:30 the fifth, at
        // 06:30Z. The missing 02:30 has its first projection at that instant,
        // so it fails only a page that needs a later start.
        let window = at("20240308T000000Z")..end;
        for (items, fails) in [(1, false), (4, false), (5, true), (9, true)] {
            let page = plan.page(window.clone(), limits(items));
            assert_eq!(page == Err(Error::MissingTime), fails, "{items}");
        }
    }
}

/// On March 10 the label 02:15 is missing, with projections 06:15Z and 07:15Z.
/// The label 01:15 is a start at 06:15Z. A rejected label counts only if its
/// first projection is before the last start that the query tests.
#[test]
fn a_rejected_label_at_the_last_start_does_not_count() {
    let text = "DTSTART;TZID=America/New_York:20240310T001500\nRRULE:FREQ=HOURLY";
    let (first, second) = ("20240310T051500Z", "20240310T061500Z");
    for zone in new_york() {
        let plan = schedule(text).compile_in(zone.clone(), REJECT).unwrap();
        let cron = Cron::parse(Dialect::Posix2017, "15 * * * *").unwrap();
        let cron = cron.compile_in(zone.clone(), Some(REJECT)).unwrap();
        let spec = Spec::new().cron_string(CronString::parse("15 * * * *").unwrap());
        let spec = spec.unwrap().compile_in(zone, Some(REJECT)).unwrap();
        let plans: [Box<dyn Query>; 5] = [
            Box::new(plan.clone()),
            Box::new(cron),
            Box::new(spec.clone()),
            Box::new(only(plan)),
            Box::new(only(spec)),
        ];
        for (i, plan) in plans.iter().enumerate() {
            let page = |b: &str, items| plan.page(at("20240310T050000Z")..at(b), limits(items));
            let day = "20240311T000000Z";
            // The lookahead is 06:15Z.
            assert_eq!(page(day, 1), found(&[(first, first)], Some(first)), "{i}");
            // The lookahead would be 07:15Z.
            assert_eq!(page(day, 2), Err(Error::MissingTime), "{i}");
            let rest = plan.after(at("20240310T050000Z")..at(day), at(first), limits(1));
            assert_eq!(rest, Err(Error::MissingTime), "{i}");
            assert_eq!(page(second, 2), found(&[(first, first)], None), "{i}");
            // The search goes on from 06:15Z to the end of the window.
            let past = page("20240310T070000Z", 2);
            assert_eq!(past, Err(Error::MissingTime), "{i}");
        }
        // That is also so if nothing is left there. The profile does not say
        // whether it holds for a set, which asks its members from 06:15:01Z.
        let end = at("20240310T061501Z");
        for (i, plan) in plans[..3].iter().enumerate() {
            let past = plan.page(at("20240310T050000Z")..end, limits(2));
            assert_eq!(past, Err(Error::MissingTime), "{i}");
        }
    }
}

/// A length of the whole axis reaches back to the first second from any
/// window. `work` bounds the search.
#[test]
fn the_longest_length_stays_within_work() {
    let axis = Length::exact(315_537_897_599);
    let first = "00010101T000000Z";
    let last = QueryTime::from_unix(at(LAST).unix_seconds(), 1).unwrap();
    let window = QueryTime::from(at(LAST))..last;
    // The one start of the first second ends at the last one, exclusive.
    let plan = utc(&format!("DTSTART:{first}")).lasting(axis).unwrap();
    assert_eq!(
        plan.first(window.clone(), limits(9)).map(read),
        found(&[], None)
    );
    let window = plus(at(LAST), -1)..at(LAST);
    assert_eq!(
        plan.page(window.clone(), limits(9)),
        found(&[(first, LAST)], None)
    );
    // Every later start of the hourly rule is in progress there too, and none
    // has a supported end.
    let hourly = utc(&format!("DTSTART:{first}\nRRULE:FREQ=HOURLY"));
    let hourly = hourly.lasting(axis).unwrap();
    assert_eq!(
        hourly.page(window.clone(), limits(1)),
        found(&[(first, LAST)], Some(first))
    );
    assert_eq!(
        hourly.page(window.clone(), limits(2)),
        Err(Error::OutOfRange)
    );
    // February 30 is searched for 400 years, which hold 4,400 other months and
    // 11,297 days in February.
    let never = cron("0 0 30 2 *").lasting(axis).unwrap();
    let work = |work| Limits { items: 9, work };
    assert_eq!(never.page(window.clone(), work(100_000)), found(&[], None));
    assert_eq!(never.page(window, work(15_000)), Err(Error::BudgetExceeded));
}

// ---- sets and members ----

/// A member of a caller's own type, without `spans`.
struct Own<T>(T);
impl<T: Occurrences> Occurrences for Own<T> {
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        self.0.next(after, work)
    }
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        self.0.matches(t, work)
    }
    fn first_in(&self, window: Range<Instant>, work: usize) -> Result<Option<Instant>, Error> {
        self.0.first_in(window, work)
    }
}

#[test]
fn a_member_without_spans_has_length_zero() {
    let hour = || cron("0 9 * * *").lasting(Length::exact(3600)).unwrap();
    let nine = "20240102T090000Z";
    let window = |start, end| at(start)..at(end);
    let set = only(Own(hour()));
    let day = window("20240102T000000Z", "20240103T000000Z");
    assert_eq!(
        set.page(day.clone(), limits(9)),
        found(&[(nine, nine)], None)
    );
    let within = window("20240102T093000Z", "20240102T100000Z");
    assert_eq!(set.page(within.clone(), limits(9)), found(&[], None));
    let long = ("20240102T090000Z", "20240102T100000Z");
    assert_eq!(only(hour()).page(within, limits(9)), found(&[long], None));
    // A cursor holds for it too.
    let two = window("20240102T000000Z", "20240104T000000Z");
    assert_eq!(
        set.page(two.clone(), limits(1)),
        found(&[(nine, nine)], Some(nine))
    );
    let next = "20240103T090000Z";
    assert_eq!(
        set.after(two, at(nine), limits(1)),
        found(&[(next, next)], None)
    );
}

fn through(member: impl Occurrences + Send + Sync + 'static) {
    let half = on_the_second("093000")..on_the_second("093100");
    let nine = at("20240102T090000Z");
    let end = at("20240102T100000Z");
    assert_eq!(
        member.spans(half.clone(), None, 100),
        Ok(Some((nine, Some(end))))
    );
    assert_eq!(member.spans(half.clone(), Some(nine), 100), Ok(None));
    let page = only(member).first(half, limits(9)).map(read);
    assert_eq!(page, Ok((vec![(nine, end)], None)));
}

#[test]
fn a_box_and_an_arc_forward_spans() {
    let plan = || cron("0 9 * * *").lasting(Length::exact(3600)).unwrap();
    through(plan());
    through(Box::new(plan()));
    through(Arc::new(plan()));
    let member: Box<dyn Occurrences + Send + Sync> = Box::new(plan());
    through(member);
    let member: Arc<dyn Occurrences + Send + Sync> = Arc::new(plan());
    through(member);
}

/// An `Arc` answers the other queries as its plan too.
#[test]
fn an_arc_answers_as_its_plan() {
    let shared: Arc<dyn Occurrences> = Arc::new(cron("0 9 * * *"));
    let (t, day) = (at("20240102T090000Z"), at("20240103T000000Z"));
    assert_eq!(Occurrences::matches(&shared, t, 100), Ok(true));
    assert_eq!(Occurrences::matches(&shared, day, 100), Ok(false));
    assert_eq!(Occurrences::first_in(&shared, t..day, 100), Ok(Some(t)));
    let next = Next::At(at("20240103T090000Z"));
    assert_eq!(Occurrences::next(&shared, t, 100), Ok(next));
}

/// Members can share a start, which gives one item with the latest end, and an
/// exclusion removes by start alone.
#[test]
fn a_set_merges_by_start() {
    let cron = |text, seconds| cron(text).lasting(Length::exact(seconds)).unwrap();
    let set = RecurrenceSet::new()
        .include(cron("0 9 * * *", 1800))
        .include(cron("0 9,10 * * *", 7200))
        .include(cron("0 11 * * *", 60))
        // Covers 10:00 to 11:30 and starts only at 10:00.
        .exclude(cron("0 10 * * *", 5400));
    let day = at("20240102T000000Z")..at("20240103T000000Z");
    let nine = ("20240102T090000Z", "20240102T110000Z");
    let eleven = ("20240102T110000Z", "20240102T110100Z");
    assert_eq!(
        set.page(day.clone(), limits(9)),
        found(&[nine, eleven], None)
    );
    assert_eq!(
        set.page(day.clone(), limits(1)),
        found(&[nine], Some(nine.0))
    );
    assert_eq!(
        set.after(day, at(nine.0), limits(1)),
        found(&[eleven], None)
    );
    // The shorter member has ended.
    let late = at("20240102T100000Z")..at("20240102T103000Z");
    assert_eq!(set.page(late.clone(), limits(9)), found(&[nine], None));
    let outer = only(set).include(utc("DTSTART:20240102T100000Z"));
    let ten = ("20240102T100000Z", "20240102T100000Z");
    assert_eq!(outer.page(late, limits(9)), found(&[nine, ten], None));
    let none = RecurrenceSet::new();
    let free = Limits { items: 1, work: 0 };
    let day = at("20240102T000000Z")..at("20240103T000000Z");
    assert_eq!(none.page(day, free), found(&[], None));
}

/// An end outside the supported years counts only if its start is an item.
#[test]
fn an_excluded_start_has_no_end() {
    let long = cron("0 9 31 12 *").lasting(Length::exact(86_400)).unwrap();
    let window = at("99991231T000000Z")..at("99991231T120000Z");
    let set = only(long.clone());
    assert_eq!(set.page(window.clone(), limits(9)), Err(Error::OutOfRange));
    let set = only(long).exclude(utc("DTSTART:99991231T090000Z"));
    assert_eq!(set.page(window, limits(9)), found(&[], None));
}

/// The members of a spec fail only up to the last start that the page tests,
/// although one of them has no start before the missing time.
#[test]
fn a_spec_does_not_fail_beyond_its_lookahead() {
    let calendar = |hour, day| {
        let calendar = Calendar::daily().with(Field::Hour, &[Span::value(hour)]);
        let calendar = calendar.unwrap().with(Field::Minute, &[Span::value(30)]);
        let calendar = calendar.unwrap().with(Field::Month, &[Span::value(3)]);
        calendar.unwrap().with(Field::DayOfMonth, &[day]).unwrap()
    };
    let spec = Spec::new()
        .calendar(calendar(2, Span::value(10)))
        .and_then(|spec| spec.calendar(calendar(12, Span::span(1, 31))))
        .unwrap();
    let window = at("20240308T000000Z")..at("20240320T000000Z");
    let eighth = "20240308T173000Z";
    let ninth = "20240309T173000Z";
    for zone in new_york() {
        let plan = spec.compile_in(zone, Some(REJECT)).unwrap();
        assert_eq!(
            plan.page(window.clone(), limits(1)),
            found(&[(eighth, eighth)], Some(eighth))
        );
        assert_eq!(
            plan.page(window.clone(), limits(2)),
            Err(Error::MissingTime)
        );
        assert_eq!(
            plan.after(window.clone(), at(ninth), limits(9)),
            Err(Error::MissingTime)
        );
    }
}

// ---- properties ----

/// A fixed sequence of numbers below `n`.
struct Draw(u64);
impl Draw {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u64) as usize]
    }
}

/// Pages of any size, joined, equal one page. That page equals a test of every
/// start before the end of the window, one by one.
fn check(plan: &(impl Query + ?Sized), all: &[(Instant, Instant)], draw: &mut Draw, case: &str) {
    let from = at("20240305T000000Z");
    for _ in 0..8 {
        let a = plus(from, draw.below(12 * 86_400) as i64);
        let width = draw.pick(&[1, 60, 3_600, 90_000, 400_000]);
        let window = a..plus(a, 1 + draw.below(width) as i64);
        let expected: Vec<_> = all
            .iter()
            .copied()
            .filter(|&(s, e)| s < window.end && (e > a || s >= a))
            .collect();
        let whole = plan.page(window.clone(), limits(2_000));
        assert_eq!(whole, Ok((expected, None)), "{case} {window:?}");
        for items in [1, 2, 5] {
            let joined = plan.joined(window.clone(), limits(items));
            assert_eq!(joined, whole, "{case} {window:?} by {items}");
        }
    }
}

#[test]
fn pages_join_and_equal_a_test_of_each_start() {
    let mut draw = Draw(3);
    let window = at("20240220T000000Z")..at("20240325T000000Z");
    let lengths = ["PT1S", "PT50M", "PT26H", "P1D", "P1DT7H", "P1W"];
    let skip_both = LITERAL_CLOCK;
    for round in 0..40 {
        let policy = draw.pick(&[PRE_TRANSITION, skip_both, PRE_TRANSITION.elapsed()]);
        let rule = draw.pick(&[
            "FREQ=MINUTELY;INTERVAL=47",
            "FREQ=HOURLY;BYMINUTE=0,30;BYHOUR=1,2,3,4",
            "FREQ=DAILY;BYHOUR=1,2,3;BYMINUTE=10,30",
            "FREQ=DAILY;COUNT=25",
            "FREQ=WEEKLY;BYDAY=TU,SU;BYHOUR=2",
            "FREQ=HOURLY;COUNT=700",
        ]);
        let length = draw.pick(&lengths);
        let text = format!(
            "DTSTART;TZID=America/New_York:20240220T023000\nRRULE:{rule}\n\
             RDATE;TZID=America/New_York:20240309T121500,20240310T033000\n\
             EXDATE;TZID=America/New_York:20240308T023000"
        );
        let schedule = schedule(&text);
        let zones = new_york();
        let zone = zones[round % zones.len()].clone();
        // Elapsed time refuses BY parts finer than the frequency.
        let Ok(plan) = schedule.compile_in(zone.clone(), policy) else {
            assert!(text.contains("HOURLY;BYMINUTE"), "{text}");
            continue;
        };
        let plan = plan.lasting(length.parse().unwrap()).unwrap();
        let case = format!("{text} {length} {policy:?}");
        let starts = plan.between(window.clone(), limits(9_999)).unwrap().items;
        let end = |s| plan.end_of(s, 100_000).unwrap().unwrap();
        let all: Vec<_> = starts.into_iter().map(|s| (s, end(s))).collect();
        check(&plan, &all, &mut draw, &case);
        check(&only(plan), &all, &mut draw, &case);

        let text = draw.pick(&["*/47 * * * *", "30 1-3 * * *", "0,30 2 8-12 * *"]);
        let cron = Cron::parse(Dialect::Vixie, text).unwrap();
        let cron = cron.compile_in(zone.clone(), Some(policy)).unwrap();
        let cron = cron.lasting(length.parse().unwrap()).unwrap();
        let starts = cron.between(window.clone(), limits(9_999)).unwrap().items;
        let end = |s| cron.end_of(s, 100_000).unwrap().unwrap();
        let all: Vec<_> = starts.into_iter().map(|s| (s, end(s))).collect();
        let case = format!("{text} {length} {policy:?}");
        check(&cron, &all, &mut draw, &case);
        check(&only(cron), &all, &mut draw, &case);

        let hours = Calendar::daily().with(Field::Hour, &[Span::span(1, 3)]);
        let hours = hours
            .unwrap()
            .with(Field::Minute, &[Span::value(30)])
            .unwrap();
        let two = Calendar::daily()
            .with(Field::Hour, &[Span::value(2)])
            .unwrap();
        let two = two.with(Field::Minute, &[Span::value(30)]).unwrap();
        let spec = Spec::new()
            .calendar(hours)
            .and_then(|spec| spec.interval(Interval::new(7 * 3_600, 1_800).unwrap()))
            .and_then(|spec| spec.interval(Interval::new(86_400, 23_400).unwrap()))
            .and_then(|spec| spec.exclude(two))
            .unwrap();
        let spec = spec.compile_in(zone, Some(policy)).unwrap();
        let spec = spec.lasting(length.parse().unwrap()).unwrap();
        let starts = spec.between(window.clone(), limits(9_999)).unwrap().items;
        let end = |s| spec.end_of(s, 100_000).unwrap().unwrap();
        let all: Vec<_> = starts.into_iter().map(|s| (s, end(s))).collect();
        check(&spec, &all, &mut draw, &format!("spec {length} {policy:?}"));
    }
}

// ---- "Periods in an overlap query" in docs/rfc5545.md ----

/// June 3, 4 and 5 from 12:00 to 13:00 in New York, 16:00Z to 17:00Z.
fn noon_series(period: &str) -> String {
    format!(
        "DTSTART;TZID={NEW_YORK}:20240603T120000\nDTEND;TZID={NEW_YORK}:20240603T130000\n\
         RRULE:FREQ=DAILY;COUNT=3\nRDATE;TZID={NEW_YORK};VALUE=PERIOD:{period}"
    )
}
fn zoned(text: &str, policy: Policy) -> Vec<Plan> {
    let schedule = schedule(text);
    let compile = |zone| schedule.compile_in(zone, policy).expect(text);
    new_york().into_iter().map(compile).collect()
}
const NOON: (&str, &str) = ("20240604T160000Z", "20240604T170000Z");

/// "the window June 4 from 16:30Z to 17:00Z is empty: the only occurrence of
/// that day has ended."
#[test]
fn a_shorter_period_has_ended() {
    let short = ("20240604T160000Z", "20240604T163000Z");
    let half = at("20240604T163000Z")..at("20240604T170000Z");
    let before = at("20240604T162959Z")..at("20240604T170000Z");
    for plan in zoned(&noon_series("20240604T120000/PT30M"), PRE_TRANSITION) {
        assert_eq!(plan.page(half.clone(), limits(9)), found(&[], None));
        let page = plan.page(before.clone(), limits(9));
        assert_eq!(page, found(&[short], None));
        // "a set of this series and the plain noon series has June 4 from
        // 16:00Z to 17:00Z."
        let plain = zoned(&noon_series("20240604T180000/PT1H"), PRE_TRANSITION).remove(0);
        let set = RecurrenceSet::new().include(plan).include(plain);
        let page = set.page(half.clone(), limits(9));
        assert_eq!(page, found(&[NOON], None));
    }
}

/// "The noon series with period May 31 12:00/P7D has an occurrence from May 31
/// 16:00Z to June 7 16:00Z. The window June 5 from 18:00Z to 19:00Z meets it."
#[test]
fn a_long_period_is_in_progress() {
    let long = ("20240531T160000Z", "20240607T160000Z");
    let window = at("20240605T180000Z")..at("20240605T190000Z");
    let period = "20240531T120000/P7D";
    for plan in zoned(&noon_series(period), PRE_TRANSITION) {
        for items in [1, 9] {
            let page = plan.page(window.clone(), limits(items));
            assert_eq!(page, found(&[long], None));
        }
        let set = only(only(plan.clone()));
        let page = set.page(window.clone(), limits(9));
        assert_eq!(page, found(&[long], None));
        let last = at("20240607T155959Z")..at("20240607T160000Z");
        assert_eq!(plan.page(last, limits(9)), found(&[long], None));
        let past = at("20240607T160000Z")..at("20240608T000000Z");
        assert_eq!(plan.page(past, limits(9)), found(&[], None));
        // Pages of one item through all that is in progress on June 4.
        let noon = at("20240604T160000Z")..at("20240604T163000Z");
        let page = plan.joined(noon, limits(1));
        assert_eq!(page, found(&[long, NOON], None));
    }
}

/// "Daily at 02:30 in New York from March 8, 2024 for one hour, gap Error, with
/// period March 1 12:00/P14D".
fn daily_in_the_gap(more: &str) -> String {
    format!("DTSTART;TZID={NEW_YORK}:20240308T023000\nDURATION:PT1H\nRRULE:FREQ=DAILY\n{more}")
}
#[test]
fn a_long_period_widens_the_span_of_an_error() {
    let mut zones = new_york();
    zones[0] = table(
        NEW_YORK,
        -5 * HOUR,
        &[
            ("20240310T070000Z", -4 * HOUR),
            ("20241103T060000Z", -5 * HOUR),
            ("20250309T070000Z", -4 * HOUR),
        ],
    );
    let period = format!("RDATE;TZID={NEW_YORK};VALUE=PERIOD:20240301T120000/P14D");
    let exdate = format!("{period}\nEXDATE;TZID={NEW_YORK}:20240301T120000");
    let march_20 = at("20240320T180000Z")..at("20240320T190000Z");
    let a_year_later = at("20250320T180000Z")..at("20250320T190000Z");
    let inside = at("20240312T180000Z")..at("20240312T190000Z");
    // The lower bound is 14 days and an hour of V before the window, plus a
    // second. March 10 02:30 projects to 06:30Z and 07:30Z, and that is the
    // bound of a window from March 24 08:29:59Z.
    let edge = |t: &str| at(t)..plus(at(t), 1);
    for zone in zones {
        let plan = |more: &str, policy| {
            let schedule = schedule(&daily_in_the_gap(more));
            schedule.compile_in(zone.clone(), policy).unwrap()
        };
        let without = plan("", REJECT);
        // "every period as written, excluded, skipped or merged ones included"
        for with in [plan(&period, REJECT), plan(&exdate, REJECT)] {
            for window in [&march_20, &a_year_later, &inside] {
                let page = with.page(window.clone(), limits(9));
                assert_eq!(page, Err(Error::MissingTime));
            }
            for window in [&march_20, &a_year_later] {
                let page = without.page(window.clone(), limits(9));
                assert_eq!(page, found(&[], None));
            }
            let page = with.page(edge("20240324T082959Z"), limits(9));
            assert_eq!(page, Err(Error::MissingTime));
            let page = with.page(edge("20240324T083000Z"), limits(9));
            assert_eq!(page, found(&[], None));
            // A query for starts takes no length.
            let starts = with.between(march_20.clone(), limits(9)).unwrap();
            assert_eq!(starts.items, []);
        }
        let skipped = format!("RDATE;TZID={NEW_YORK};VALUE=PERIOD:20240310T023000/P14D");
        let schedule = schedule(&format!("{}{period}", daily_in_the_gap("")));
        let first = schedule.compile_in(zone.clone(), PRE_TRANSITION).unwrap();
        let long = ("20240301T170000Z", "20240315T160000Z");
        let page = first.page(inside.clone(), limits(9));
        assert_eq!(page, found(&[long], None));
        // Gap Skip and overlap Error: the skipped period reaches back to the
        // repeated 01:30 of November 3.
        let policy = Policy {
            gap: Gap::Skip,
            ..REJECT
        };
        let november = at("20241112T180000Z")..at("20241112T190000Z");
        for (more, expected) in [
            (&*skipped, Err(Error::RepeatedTime)),
            ("", found(&[], None)),
        ] {
            let text = daily_in_the_gap(more).replace("T023000\nD", "T013000\nD");
            let plan = Schedule::parse(&text).unwrap();
            let plan = plan.compile_in(zone.clone(), policy).unwrap();
            assert_eq!(plan.page(november.clone(), limits(9)), expected);
        }
    }
}

/// Every window against a test of each start, for schedules with periods of
/// all kinds around both clock changes.
#[test]
fn pages_of_periods_equal_a_test_of_each_start() {
    let mut draw = Draw(41);
    let policies = [
        PRE_TRANSITION,
        LITERAL_CLOCK,
        Policy {
            gap: Gap::ShiftBackward,
            overlap: Overlap::Later,
            ..PRE_TRANSITION
        },
        PRE_TRANSITION.elapsed(),
    ];
    let rules = [
        "RRULE:FREQ=HOURLY;INTERVAL=5;COUNT=400",
        "RRULE:FREQ=MINUTELY;INTERVAL=90;UNTIL=20241201T000000Z",
        "RRULE:FREQ=DAILY",
        "RRULE:FREQ=WEEKLY;COUNT=60",
        "",
    ];
    let ends = [
        "PT1S", "PT45M", "PT5H", "P1D", "P1DT1H", "P3D", "PT72H", "P2W",
    ];
    for case in 0..160 {
        let month = draw.pick(&["202403", "202411"]);
        let (first, days) = if month == "202403" { (8, 5) } else { (1, 5) };
        let mut text = format!("DTSTART;TZID={NEW_YORK}:{month}01T013000\n");
        text += draw.pick(&["", "DURATION:PT2H\n", "DURATION:P1D\n"]);
        text += draw.pick(&rules);
        let mut utc = String::new();
        for _ in 0..1 + draw.below(5) {
            let day = first + draw.below(days);
            let hour = draw.below(5);
            let half = draw.pick(&["00", "30"]);
            let end = draw.pick(&ends);
            let start = format!("{month}{day:02}T{hour:02}{half}00");
            text += &format!("\nRDATE;TZID={NEW_YORK};VALUE=PERIOD:{start}/{end}");
            let day = first + draw.below(days);
            utc = format!("{month}{day:02}T{:02}{half}00Z", 5 + draw.below(5));
        }
        text += &format!("\nRDATE;VALUE=PERIOD:{utc}/{}", draw.pick(&ends));
        text += &format!("\nEXDATE;TZID={NEW_YORK}:{month}{first:02}T023000");
        let policy = draw.pick(&policies);
        for plan in zoned(&text, policy) {
            let last = if month == "202403" {
                "20240420T000000Z"
            } else {
                "20241220T000000Z"
            };
            let mut all = vec![];
            let window = at("20240101T000000Z")..at(last);
            for s in plan.between(window, limits(65_536)).unwrap().items {
                all.push((s, plan.end_of(s, 1_000_000).unwrap().unwrap()));
            }
            for _ in 0..12 {
                let day = first + draw.below(20);
                let a = at(&format!("{month}{day:02}T000000Z"));
                let a = plus(a, draw.below(86_400) as i64);
                let b = plus(a, 1 + draw.below(200_000) as i64);
                let met = |&&(s, e): &&(Instant, Instant)| s < b && (e > a || s >= a);
                let expected: Vec<_> = all.iter().filter(met).copied().collect();
                for items in [1, 3, 500] {
                    let page = plan.joined(a..b, limits(items));
                    assert_eq!(page, Ok((expected.clone(), None)), "{case} {text}");
                }
            }
        }
    }
}
