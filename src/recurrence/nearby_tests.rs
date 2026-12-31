//! Scans that use the offsets near a query, against the same rule in a table
//! zone with the same changes. A table never has a [`Neighborhood`], so its
//! scans use the bounds of the whole zone.
use super::super::{
    calendar::{parse_local, DAY, END},
    resolution::{Gap, Mapping, Overlap, Policy, LITERAL_CLOCK, PRE_TRANSITION},
    zone::Neighborhood,
    Error, IanaZone, Instant, Plan, Schedule, Transition, Zone,
};
use super::{effort::measure, Budget, Limits, Next, Page, Reached, Retained, Scan};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

const GAPS: [Gap; 5] = [
    Gap::Skip,
    Gap::ShiftForward,
    Gap::ShiftBackward,
    Gap::Transition,
    Gap::Error,
];
const OVERLAPS: [Overlap; 5] = [
    Overlap::Earlier,
    Overlap::Later,
    Overlap::Both,
    Overlap::Skip,
    Overlap::Error,
];

/// A zone, a local time before its changes of interest and how many to take.
type Place = (&'static str, &'static str, usize);
const ZONES: [Place; 8] = [
    ("America/New_York", "20240101T000000", 2),
    ("Australia/Lord_Howe", "20240101T000000", 2),
    // The date line, a change of a whole day.
    ("Pacific/Apia", "20111201T000000", 1),
    ("Asia/Kathmandu", "19851201T000000", 1),
    ("Europe/Dublin", "20240101T000000", 2),
    ("Antarctica/Troll", "20240101T000000", 2),
    // Two changes about a month apart.
    ("Africa/Casablanca", "20240301T000000", 2),
    // The last listed change, where Jiff is wrong for an hour.
    ("America/Nuuk", "20230901T000000", 2),
];

/// The zone and a table with its changes from sixty days before `from` on.
/// Also the changes from `from` on, as the instant and the size.
fn load((name, from, n): Place) -> (Zone, Zone, Vec<(i64, i64)>) {
    let (canonical, data) = jiff_tzdb::get(name).unwrap();
    let zone = jiff::tz::TimeZone::tzif(canonical, data).unwrap();
    let from = parse_local(from).unwrap();
    let stamp = |t: i64| jiff::Timestamp::from_second(Instant(t).unix_seconds()).unwrap();
    let offset = |t: i64| zone.to_offset(stamp(t)).seconds();
    let first = from - 60 * DAY;
    let changes: Vec<_> = zone
        .following(stamp(first))
        .take(n + 4)
        .map(|c| Instant::from_unix(c.timestamp().as_second()).unwrap())
        .map(|at| Transition {
            at,
            offset: offset(at.0),
        })
        .collect();
    let table = Zone::new(name, "table", offset(first), &changes).unwrap();
    let near = changes.iter().map(|c| c.at.0).filter(|&at| at >= from);
    let near = near.map(|at| (at, i64::from(offset(at) - offset(at - 1)).abs()));
    let near = near.take(n).collect();
    (IanaZone::load(name).unwrap().as_zone(), table, near)
}

/// Instants around a change at `at` whose offsets differ by `width`.
fn cursors(at: i64, width: i64) -> Vec<i64> {
    let mut out = Vec::new();
    for d in [0, 60, 6 * 3600, DAY, 2 * DAY, 3 * DAY, 4 * DAY, 5 * DAY] {
        out.extend([-d, d]);
    }
    for d in [width, 2 * width] {
        out.extend([-d, d]);
    }
    let mut out: Vec<_> = out
        .iter()
        // Every rule below has labels at second 17.
        .flat_map(|d| [-1, 0, 1, 17, 18].map(|s| at + d + s))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The contract of `Neighborhood::offsets`, read from the mapping of labels.
#[test]
fn offsets_near_a_cursor_bound_its_labels() {
    let (mut checked, mut tight) = (0, 0);
    for place in ZONES {
        let (zone, _, changes) = load(place);
        let range = |label| match zone.mapping(label).unwrap() {
            Mapping::Unique(t) => (t, t),
            Mapping::Gap {
                backward, forward, ..
            } => (backward, forward),
            Mapping::Overlap { earlier, later } => (earlier, later),
        };
        for (at, width) in changes {
            for lo in cursors(at, width) {
                let Some(near) = zone.neighborhood(lo) else {
                    continue;
                };
                let reach = Neighborhood::REACH;
                let ahead = cursors(at, width).into_iter().chain([lo, lo + reach]);
                for t in ahead.filter(|t| (lo..=lo + reach).contains(t)) {
                    let (min, max) = near.offsets(t);
                    let steps = (0..=26).map(|n| n * 3600);
                    for d in steps.flat_map(|n| [n, n + 1, n + 60, n + 1800]) {
                        let case = (place.0, Instant(lo), Instant(t), d);
                        assert!(range(t + max + d).0 >= t, "{case:?}");
                        if t == lo {
                            assert!(range(t + min - 1 - d).1 < t, "{case:?}");
                        }
                    }
                    checked += 1;
                    // The label at `t` is the first that a query needs, so a
                    // bound that is one second wider is seen here.
                    tight += usize::from(min == max && range(t + min).0 == t);
                }
            }
        }
    }
    assert!(checked > 1000 && tight * 2 > checked, "{tight} {checked}");
}

/// What a query found, without the types that differ in no way here.
fn outcomes(plan: &Plan, lo: i64, hi: i64, items: usize) -> Vec<Result<Page, Error>> {
    let limits = Limits {
        items,
        work: usize::MAX,
    };
    let one = |t: i64| Page {
        items: alloc::vec![Instant(t)],
        more: None,
    };
    let none = || Page {
        items: Vec::new(),
        more: None,
    };
    let window = || Instant(lo)..Instant(hi);
    let mut out = Vec::new();
    // The public successor has a shortcut, so ask the scan as well.
    out.extend([
        plan.between(window(), limits),
        plan.resume(window(), Instant(lo), limits),
        plan.matches(Instant(lo), usize::MAX)
            .map(|hit| if hit { one(lo) } else { none() }),
        plan.0
            .collect(lo, super::END, 1, usize::MAX)
            .map(|found| found.point().map_or_else(none, one)),
    ]);
    let mut page = plan.first_page(window(), limits);
    while let Ok(p) = page {
        out.push(Ok(Page {
            items: p.items,
            more: p.more.as_ref().map(|c| c.last()),
        }));
        let Some(cursor) = p.more.filter(|_| out.len() < 8) else {
            return out;
        };
        page = plan.next_page(window(), &cursor, limits);
    }
    out.push(Err(page.unwrap_err()));
    out
}

const RULES: [&str; 8] = [
    "FREQ=HOURLY",
    // A period of one second shows a bound that is one second off.
    "FREQ=SECONDLY;INTERVAL=1200",
    "FREQ=HOURLY;INTERVAL=5;BYMINUTE=0,30,59",
    "FREQ=MINUTELY;INTERVAL=20;BYDAY=SA,SU,MO,TU",
    "FREQ=HOURLY;BYHOUR=0,1,2,3,23",
    "FREQ=MINUTELY",
    "FREQ=MINUTELY;BYDAY=SU,MO,FR;BYSECOND=17,59",
    "FREQ=MINUTELY;INTERVAL=45",
];

/// Compare every query under each policy. Returns the comparisons and errors.
fn sweep(zones: &[Place], rules: &[&str], ends: &[&str], every: usize) -> (usize, usize) {
    let (mut compared, mut errors, mut turn) = (0, 0, 0);
    for &place in zones {
        let (zone, table, changes) = load(place);
        for (at, width) in changes {
            // At most a week before the cursors, because a counted rule can
            // be read from there in full.
            let day = (at / DAY - 6) * DAY;
            for (rule, end) in rules.iter().flat_map(|r| ends.iter().map(move |e| (r, e))) {
                // Take the first start that the BY parts allow.
                let schedule = |label: i64| {
                    let text = |t: i64| String::from(Instant(t).to_string().trim_end_matches('Z'));
                    let name = place.0;
                    let end = end
                        .replace("{UNTIL}", &format!("{}Z", text(at + 1800)))
                        .replace("{ZONE}", name)
                        .replace("{NEAR}", &text(at / 3600 * 3600 + 3600 - 5 * 3600))
                        .replace("{FAR}", &text(at + DAY / 2 + 61));
                    let source = format!(
                        "DTSTART;TZID={name}:{}\nRRULE:{rule}{end}",
                        text(label + 17)
                    );
                    Some((Schedule::parse(&source).ok()?, source))
                };
                let (schedule, source) = (0..96).find_map(|h| schedule(day + h * 3600)).unwrap();
                for gap in GAPS {
                    for overlap in OVERLAPS {
                        let policy = Policy {
                            gap,
                            overlap,
                            ..PRE_TRANSITION
                        };
                        let near = schedule.compile_in(zone.clone(), policy);
                        let wide = schedule.compile_in(table.clone(), policy);
                        let (near, wide) = match (near, wide) {
                            (Ok(near), Ok(wide)) => (near, wide),
                            (near, wide) => {
                                assert_eq!(near.err(), wide.err(), "{source}");
                                continue;
                            }
                        };
                        for lo in cursors(at, width) {
                            turn += 1;
                            if turn % every != 0 {
                                continue;
                            }
                            let length = [1, 3600, DAY, 3 * DAY][turn / every % 4];
                            let items = 1 + turn / every % 3;
                            let expected = outcomes(&wide, lo, lo + length, items);
                            let found = outcomes(&near, lo, lo + length, items);
                            assert_eq!(
                                found,
                                expected,
                                "{source}\n{policy:?} from {} for {length} s, {items} items",
                                Instant(lo)
                            );
                            compared += 1;
                            errors += expected.iter().filter(|r| r.is_err()).count();
                        }
                    }
                }
            }
        }
    }
    (compared, errors)
}

const ENDS: [&str; 4] = [
    "",
    ";COUNT=150",
    ";UNTIL={UNTIL}",
    "\nRDATE;TZID={ZONE}:{FAR}\nEXDATE;TZID={ZONE}:{NEAR}",
];

#[test]
fn queries_near_a_change_match_a_table() {
    let (compared, errors) = sweep(&ZONES, &RULES[..5], &ENDS, 41);
    assert!(compared > 5000 && errors > 500, "{compared} {errors}");
}

/// The name puts it among the release sweeps of `mise run sweeps`.
#[test]
#[ignore = "run in release"]
fn one_change_windows_full_sweep() {
    let (compared, errors) = sweep(&ZONES, &RULES, &ENDS, 1);
    extern crate std;
    std::eprintln!("compared {compared} errors {errors}");
    assert!(compared > 300_000 && errors > 30_000, "{compared} {errors}");
}

/// The offsets near the start of a window say nothing about its far end.
#[test]
fn a_change_late_in_a_window_is_seen() {
    // Sunday 10 March 2024 starts at 05:00 UTC in New York. Labels 00:00 to
    // 01:59 are 05:00 to 06:59 UTC. Labels 02:00 to 02:59 do not exist and
    // are skipped. Labels 03:00 to 03:29 are 07:00 to 07:29 UTC.
    let source = "DTSTART;TZID=America/New_York:20240303T000000\nRRULE:FREQ=MINUTELY;BYDAY=SU";
    let zone = IanaZone::load("America/New_York").unwrap().as_zone();
    let schedule = Schedule::parse(source).unwrap();
    let plan = schedule.compile_in(zone, LITERAL_CLOCK).unwrap();
    let at = |text: &str| text.parse::<Instant>().unwrap();
    let limits = Limits {
        items: 1000,
        work: 100_000,
    };
    let window = at("20240305T060000Z")..at("20240310T073000Z");
    let page = plan.between(window, limits).unwrap();
    assert_eq!(page.items.len(), 150);
    assert_eq!(page.items[0], at("20240310T050000Z"));
    assert_eq!(page.items[149], at("20240310T072900Z"));
}

/// A cursor names a period as far before its last item as the least offset of
/// the zone. The scan skips that period in summer, but has to report it.
#[test]
fn a_cursor_of_a_counted_rule_still_has_a_restart() {
    let source = "DTSTART;TZID=America/New_York:19900101T000000\nRRULE:FREQ=HOURLY;COUNT=2000000";
    let zone = IanaZone::load("America/New_York").unwrap().as_zone();
    let schedule = Schedule::parse(source).unwrap();
    let plan = schedule.compile_in(zone, PRE_TRANSITION).unwrap();
    let at = |text: &str| text.parse::<Instant>().unwrap();
    let start = at("20500701T090000Z");
    let window = start..at("20500702T090000Z");
    let page = plan.first_page(window, Limits::default()).unwrap();
    assert_eq!((page.items.len(), page.more), (24, None));
    let limits = Limits {
        items: 1,
        work: 1000,
    };
    let window = start..at("20500702T090000Z");
    let cursor = plan.first_page(window, limits).unwrap().more.unwrap();
    let text = cursor.to_string();
    let period = i64::from_str_radix(text.split('.').nth(7).unwrap(), 16).unwrap();
    // The item is 09:00 UTC, which New York reads as 05:00 in July. The
    // restart is the last hour that starts at or before that instant at the
    // least offset, -5 hours, which is 04:00. The scan seeks to 05:00.
    let days = (start.0 / DAY) - at("19900101T000000Z").0 / DAY;
    assert_eq!(period, days * 24 + 4);
}

/// A window reads the labels in it and no others when its offset is known.
/// Every window starts at a label, so a seek that is late loses it.
#[test]
fn a_window_costs_about_its_items() {
    let zone = IanaZone::load("America/New_York").unwrap().as_zone();
    let at = |text: &str| text.parse::<Instant>().unwrap().0;
    let quiet = at("20500101T090000Z");
    let spring = at("20240310T070000Z");
    for (rule, lo, most) in [
        // Two items, the lookahead and the period that one of them is in.
        ("FREQ=MINUTELY", quiet, 4),
        ("FREQ=SECONDLY", quiet, 4),
        ("FREQ=MINUTELY;COUNT=2000000000", quiet, 5),
        ("FREQ=MINUTELY;BYDAY=MO,SA,SU", quiet, 4),
        ("FREQ=HOURLY", quiet, 4),
        // Within an hour of the change both offsets count.
        ("FREQ=MINUTELY", spring, 65),
        ("FREQ=MINUTELY", spring - 2 * 3600, 4),
        ("FREQ=MINUTELY", spring + 2 * 3600, 4),
    ] {
        let source = format!("DTSTART;TZID=America/New_York:19900101T090000\nRRULE:{rule}");
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile_in(zone.clone(), PRE_TRANSITION).unwrap();
        let limits = Limits {
            items: 2,
            work: most,
        };
        let window = Instant(lo)..Instant(lo + DAY);
        let (page, spent) = measure(|| plan.between(window, limits));
        let items = page.unwrap().items;
        assert_eq!((items.len(), items[0]), (2, Instant(lo)), "{rule} {spent}");
        assert!(spent <= most, "{rule}: {spent}");
        let (hit, spent) = measure(|| plan.matches(Instant(lo), most));
        assert!(hit == Ok(true) && spent <= most, "{rule}: {hit:?} {spent}");
        // The next page does not walk from its restart, which is earlier.
        let window = Instant(lo)..Instant(lo + DAY);
        let cursor = plan.first_page(window.clone(), limits).unwrap().more;
        let next = || plan.next_page(window, &cursor.unwrap(), limits);
        let (page, spent) = measure(next);
        assert_eq!(page.unwrap().items.len(), 2, "{rule}");
        assert!(spent <= most, "{rule}: {spent}");
    }
}

/// The restarts that a skip reports are those that a visit of every period
/// would keep: the period of the window at the least offset of the zone, and
/// then each first one that starts at least 112 seconds after the last, a
/// 32nd of the hour between its offsets. A page restarts at the last of them
/// that starts no later than its last item read at the least offset.
#[test]
fn a_cursor_names_the_restart_of_a_full_scan() {
    let zone = IanaZone::load("America/New_York").unwrap().as_zone();
    let at = |text: &str| text.parse::<Instant>().unwrap();
    // In July, so that the scan skips an hour and reports its restarts.
    let (seed, start) = (at("19900101T000000Z"), at("20500701T090000Z"));
    // The length of a period, and the periods from one restart to the next.
    for (rule, stride, step) in [
        ("SECONDLY", 1, 112),
        ("MINUTELY", 60, 2),
        ("HOURLY", 3600, 1),
    ] {
        let source = format!(
            "DTSTART;TZID=America/New_York:19900101T000000\nRRULE:FREQ={rule};COUNT=2000000000"
        );
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile_in(zone.clone(), PRE_TRANSITION).unwrap();
        let first = (start.0 - 5 * 3600 - seed.0) / stride;
        for items in [1, step, step + 1, 2 * step - 1, 2 * step, 3 * step + 1] {
            let limits = Limits {
                items: items as usize,
                work: 10_000,
            };
            let window = start..at("20500704T090000Z");
            let page = plan.first_page(window, limits).unwrap();
            assert_eq!(page.items.len(), items as usize);
            let text = page.more.unwrap().to_string();
            let field = |n| i64::from_str_radix(text.split('.').nth(n).unwrap(), 16).unwrap();
            // The last item read at the least offset is this far past `first`.
            let reach = (items - 1) * stride + 1;
            let restart = first + reach / (step * stride) * step;
            // Each earlier period has spent one COUNT.
            assert_eq!((field(7), field(8)), (restart, restart), "{rule} {items}");
        }
    }
}

/// The restarts a cursor may name, thinned as for a page.
#[derive(Default)]
struct Kept(Vec<(i64, i64, i64)>);
impl Reached for Kept {
    fn spacing(&self) -> Option<i64> {
        Some(5400)
    }
    fn reached<I>(&mut self, period: i64, used: i64, start: i64, _: &Retained<I>) {
        if self.0.last().is_none_or(|last| last.2 + 5400 <= start) {
            self.0.push((period, used, start));
        }
    }
}

/// The same scan with the bounds of the whole zone skips to a day before the
/// window and then visits every period, so it is the reference.
#[test]
fn a_skip_keeps_the_restarts_of_a_visit() {
    let zone = IanaZone::load("America/New_York").unwrap().as_zone();
    let at = |text: &str| text.parse::<Instant>().unwrap().0;
    let day = at("20500101T000000Z");
    // Far from a change, on both sides of the one in March and in November.
    let starts = [
        at("20500120T090017Z"),
        at("20500313T063000Z"),
        at("20500313T080000Z"),
        at("20501106T053000Z"),
        at("20501106T070000Z"),
    ];
    for (rule, stride) in [
        ("MINUTELY", 60),
        ("MINUTELY;INTERVAL=7", 420),
        ("SECONDLY;INTERVAL=1200", 1200),
        ("HOURLY", 3600),
    ] {
        for lo in starts {
            // A rule that goes on, and some that end around the window.
            let ends = [-20, -7, 0, 2].map(|hours| (lo - day + hours * 3600) / stride);
            for count in [1 << 30].into_iter().chain(ends) {
                let source =
                    format!("DTSTART;TZID=America/New_York:20500101T000000\nRRULE:FREQ={rule};COUNT={count}");
                let schedule = Schedule::parse(&source).unwrap();
                let plan: super::Plan = schedule.plan_in(zone.clone(), PRE_TRANSITION).unwrap();
                let case = format!("{source} from {lo}");
                let (rule, window) = (plan.schedule.rule.as_ref().unwrap(), lo..lo + DAY);
                let near = plan.near(rule, day, lo).expect("one change at most");
                let (mut skipped, mut visited) = (Kept::default(), Kept::default());
                let (mut found, mut expected) = (Retained::new(9), Retained::new(9));
                let mut budget = Budget(usize::MAX);
                Scan::new(&plan, rule, day, window.clone(), END, 9, near)
                    .run((0, 0), &mut budget, &mut found, &mut skipped)
                    .unwrap();
                Scan::new(&plan, rule, day, window, END, 9, ())
                    .run((0, 0), &mut budget, &mut expected, &mut visited)
                    .unwrap();
                let (Retained::Page(found), Retained::Page(expected)) = (found, expected) else {
                    unreachable!()
                };
                assert_eq!(found, expected, "{case}");
                // The skipping scan stops sooner, but not before the window.
                let last = skipped.0.last().unwrap().2;
                assert!(count < 1 << 30 || last >= lo - DAY / 2, "{case}");
                assert_eq!(skipped.0, visited.0[..skipped.0.len()], "{case}");
            }
        }
    }
}

/// COUNT runs out at 09:00 UTC, in a period that the seek skips. The window
/// starts an hour later, so the bounds of the whole zone do not reach past the
/// end of the rule.
#[test]
fn a_window_after_the_last_count_costs_no_work() {
    let zone = IanaZone::load("America/New_York").unwrap().as_zone();
    let source = "DTSTART;TZID=America/New_York:20500101T000000\nRRULE:FREQ=MINUTELY;COUNT=4561";
    let schedule = Schedule::parse(source).unwrap();
    let plan = schedule.compile_in(zone, PRE_TRANSITION).unwrap();
    let at = |text: &str| text.parse::<Instant>().unwrap();
    // 4,560 minutes after 05:00 UTC on 1 January.
    let last = at("20500104T090000Z");
    assert_eq!(plan.matches(last, 1000), Ok(true));
    assert_eq!(plan.next(last, 1000), Ok(Next::Exhausted));
    // DTSTART is visited first, for one unit.
    let window = at("20500104T100000Z")..at("20500105T100000Z");
    let limits = Limits { items: 5, work: 1 };
    assert_eq!(plan.between(window, limits).unwrap().items, []);
}
