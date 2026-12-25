//! Every way to search a rule against the general evaluator, which starts at
//! DTSTART and expands the BY parts of each period, or tests each step in
//! elapsed time. Both visit periods with the same code, so this checks how a
//! mode is chosen and where it starts. The visit has the independent models.
//!
//! To cover a new mode, add a row that selects it. `every_mode_has_a_row`
//! fails for a mode without one.
use super::*;
use crate::recurrence::{Transition, LITERAL_CLOCK};
use alloc::{format, string::String, vec};

const UTC: &str = "";
const TABLE: &str = "Table";

struct Row<'a> {
    mode: &'static str,
    zone: &'static str,
    policy: Policy,
    start: &'static str,
    rule: &'a str,
}
const fn row<'a>(
    mode: &'static str,
    zone: &'static str,
    policy: Policy,
    start: &'static str,
    rule: &'a str,
) -> Row<'a> {
    Row {
        mode,
        zone,
        policy,
        start,
        rule,
    }
}

const PRE: Policy = PRE_TRANSITION;
const LIT: Policy = LITERAL_CLOCK;
const REAL: Policy = PRE_TRANSITION.elapsed();
const NIGHT: &str = "20240215T013000";
const MONTH_END: &str = "20240131T090000";

#[rustfmt::skip]
const UTC_ROWS: &[Row] = &[
    row("tick ranked", UTC, PRE, NIGHT, "FREQ=HOURLY;INTERVAL=7"),
    row("tick ranked", UTC, PRE, NIGHT, "FREQ=HOURLY;INTERVAL=7;COUNT=100"),
    row("tick ranked", UTC, PRE, NIGHT, "FREQ=WEEKLY;COUNT=9;WKST=SU"),
    row("tick ranked", UTC, PRE, NIGHT, "FREQ=DAILY;UNTIL=20240320T013000Z"),
    row("product window", UTC, PRE, NIGHT, "FREQ=DAILY;BYHOUR=1,2,9"),
    row("product window", UTC, PRE, NIGHT, "FREQ=MONTHLY;UNTIL=20240615T013000Z"),
    row("weekday cycle", UTC, PRE, NIGHT, "FREQ=DAILY;BYDAY=TU,TH;COUNT=12"),
    row("weekday cycle", UTC, PRE, NIGHT, "FREQ=DAILY;INTERVAL=3;BYDAY=TU,TH,SU;COUNT=13"),
    row("product uniform", UTC, PRE, NIGHT, "FREQ=WEEKLY;BYDAY=MO,TH,SA;COUNT=20"),
    row("product uniform", UTC, PRE, NIGHT, "FREQ=WEEKLY;BYDAY=TU,TH;COUNT=1"),
    row("product uniform", UTC, PRE, NIGHT, "FREQ=DAILY;BYHOUR=0,1,9;COUNT=70"),
    row("product uniform", UTC, PRE, NIGHT, "FREQ=MONTHLY;BYMONTHDAY=10,15,20;COUNT=9"),
    row("product uniform", UTC, PRE, NIGHT, "FREQ=DAILY;BYHOUR=1,9;BYSETPOS=1;COUNT=60"),
    row("product uniform", UTC, PRE, NIGHT, "FREQ=YEARLY;COUNT=3"),
    row("product first", UTC, PRE, MONTH_END, "FREQ=MONTHLY;COUNT=5"),
    row("product first", UTC, PRE, NIGHT, "FREQ=DAILY;BYMONTH=2,4;COUNT=40"),
    // Near misses of the two shortcuts. The years after 2027 tell them apart.
    row("product first", UTC, PRE, NIGHT, "FREQ=DAILY;BYDAY=TU,TH;BYHOUR=1,9;COUNT=12"),
    row("product first", UTC, PRE, NIGHT, "FREQ=DAILY;BYDAY=TU,TH;BYMINUTE=0,30;COUNT=12"),
    row("product first", UTC, PRE, "20240101T013000", "FREQ=YEARLY;BYYEARDAY=1,366;COUNT=12"),
    row("product first", UTC, PRE, "20201231T013000", "FREQ=YEARLY;BYWEEKNO=53;COUNT=4"),
    row("product first", UTC, PRE, "20240229T013000", "FREQ=YEARLY;COUNT=3"),
    row("product first", UTC, PRE, "20240129T013000", "FREQ=MONTHLY;COUNT=60"),
    row("product first", UTC, PRE, NIGHT, "FREQ=MONTHLY;BYDAY=3TH,5TH;COUNT=30"),
    row("product first", UTC, PRE, NIGHT, "FREQ=MONTHLY;BYMONTHDAY=15,29;COUNT=30"),
];

#[rustfmt::skip]
const TABLE_ROWS: &[Row] = &[
    row("tick window", TABLE, PRE, NIGHT, "FREQ=HOURLY;INTERVAL=5"),
    row("tick window", TABLE, LIT, NIGHT, "FREQ=DAILY"),
    row("tick first", TABLE, PRE, NIGHT, "FREQ=HOURLY;INTERVAL=5;COUNT=200"),
    row("product window", TABLE, LIT, NIGHT, "FREQ=DAILY;BYHOUR=1,2"),
    row("product first", TABLE, PRE, NIGHT, "FREQ=DAILY;BYDAY=TU,TH,SU;COUNT=15"),
];

#[cfg(feature = "iana")]
const NEW_YORK: &str = "America/New_York";
#[cfg(feature = "iana")]
#[rustfmt::skip]
const IANA_ROWS: &[Row] = &[
    row("tick window near", NEW_YORK, PRE, NIGHT, "FREQ=HOURLY;INTERVAL=5"),
    row("tick window near", NEW_YORK, PRE, NIGHT, "FREQ=MINUTELY;INTERVAL=90;UNTIL=20240713T013000Z"),
    row("tick window near", NEW_YORK, PRE, NIGHT, "FREQ=MINUTELY;INTERVAL=30;UNTIL=20240320T013000Z"),
    row("tick window near", NEW_YORK, LIT, NIGHT, "FREQ=HOURLY;UNTIL=20240320T013000Z"),
    row("tick uniform near", NEW_YORK, PRE, NIGHT, "FREQ=HOURLY;INTERVAL=5;COUNT=200"),
    row("tick uniform near", NEW_YORK, PRE, NIGHT, "FREQ=MINUTELY;INTERVAL=90;COUNT=400"),
    row("tick uniform", NEW_YORK, REAL, NIGHT, "FREQ=DAILY;COUNT=40"),
    row("tick uniform", NEW_YORK, PRE, NIGHT, "FREQ=WEEKLY;COUNT=8;WKST=SU"),
    row("tick first near", NEW_YORK, LIT, NIGHT, "FREQ=HOURLY;INTERVAL=5;COUNT=200"),
    row("product window near", NEW_YORK, PRE, NIGHT, "FREQ=HOURLY;BYMINUTE=0,30;BYDAY=TU,TH,SU;UNTIL=20240713T013000Z"),
    row("product first near", NEW_YORK, PRE, NIGHT, "FREQ=HOURLY;BYHOUR=1,2,3;COUNT=20"),
    row("product window", NEW_YORK, PRE, NIGHT, "FREQ=MONTHLY;BYDAY=3TH,2SU;BYHOUR=1,2,3"),
    row("weekday cycle", NEW_YORK, PRE, NIGHT, "FREQ=DAILY;BYDAY=TU,TH,SU;COUNT=15"),
    row("product uniform", NEW_YORK, PRE, NIGHT, "FREQ=DAILY;BYHOUR=1,2,3;COUNT=100"),
    row("product uniform", NEW_YORK, PRE, NIGHT, "FREQ=WEEKLY;BYDAY=TH,SU;BYHOUR=1,2;COUNT=30"),
    row("product first", NEW_YORK, LIT, NIGHT, "FREQ=DAILY;BYHOUR=1,2,3;COUNT=100"),
];
#[cfg(not(feature = "iana"))]
const IANA_ROWS: &[Row] = &[];

/// Rules in elapsed time: without BY parts, uncounted and counted.
const ELAPSED: [&str; 4] = [
    "FREQ=MINUTELY;INTERVAL=300",
    "FREQ=MINUTELY;INTERVAL=300;COUNT=150",
    "FREQ=HOURLY;BYHOUR=1,2,3",
    "FREQ=HOURLY;BYHOUR=1,2,3;COUNT=90",
];

/// `near` tells whether the scan uses the offsets near the window. That is not
/// a form of [`Seek`]: it moves the bounds of the seek and of the stop.
fn name(candidates: Candidates, seek: Seek, near: bool) -> &'static str {
    if near {
        return match (candidates, seek) {
            (Candidates::Tick, Seek::Window) => "tick window near",
            (Candidates::Tick, Seek::Uniform) => "tick uniform near",
            (Candidates::Tick, Seek::First) => "tick first near",
            (Candidates::Product(_), Seek::Window) => "product window near",
            (Candidates::Product(_), Seek::First) => "product first near",
            // Rules with periods of less than a day in a zone are not ranked,
            // have no cycle, and are uniform only without BY parts.
            (_, Seek::Ranked | Seek::Cycle(_))
            | (Candidates::Cycle(_), Seek::Window | Seek::Uniform | Seek::First)
            | (Candidates::Product(_), Seek::Uniform) => "never chosen",
        };
    }
    // Without a wildcard, so that a new form does not compile without a name.
    match (candidates, seek) {
        (Candidates::Tick, Seek::Ranked) => "tick ranked",
        (Candidates::Tick, Seek::Window) => "tick window",
        (Candidates::Tick, Seek::Uniform) => "tick uniform",
        (Candidates::Tick, Seek::First) => "tick first",
        (Candidates::Cycle(_), Seek::Cycle(_)) => "weekday cycle",
        (Candidates::Product(_), Seek::Window) => "product window",
        (Candidates::Product(_), Seek::Uniform) => "product uniform",
        (Candidates::Product(_), Seek::First) => "product first",
        (Candidates::Tick, Seek::Cycle(_))
        | (Candidates::Cycle(_), Seek::Ranked | Seek::Window | Seek::Uniform | Seek::First)
        | (Candidates::Product(_), Seek::Ranked | Seek::Cycle(_)) => "never chosen",
    }
}

fn plan(row: &Row, dates: bool) -> Plan {
    let (tag, z) = match row.zone {
        UTC => (String::new(), "Z"),
        zone => (format!(";TZID={zone}"), ""),
    };
    let mut text = format!("DTSTART{tag}:{}{z}\nRRULE:{}", row.start, row.rule);
    if dates {
        // One early exclusion that must still spend COUNT, one inside the
        // windows, and additions on and off the clock of the rules.
        let list = |days: &[&str]| {
            let days: Vec<_> = days.iter().map(|d| format!("{d}{z}")).collect();
            days.join(",")
        };
        let out = list(&["20240222T013000", "20240312T013000"]);
        let more = list(&["20240310T040000", "20240314T013000", "20240501T000000"]);
        text += &format!("\nEXDATE{tag}:{out}\nRDATE{tag}:{more}");
    }
    let schedule = Schedule::parse(&text).unwrap();
    match row.zone {
        UTC => schedule.plan(),
        TABLE => {
            // The same two changes as New York in 2024.
            let change = |at: &str, offset| Transition {
                at: at.parse().unwrap(),
                offset,
            };
            let changes = [
                change("20240310T070000Z", -14_400),
                change("20241103T060000Z", -18_000),
            ];
            let zone = Zone::new(TABLE, "1", -18_000, &changes).unwrap();
            schedule.plan_in(zone, row.policy)
        }
        #[cfg(feature = "iana")]
        zone => {
            let zone = crate::recurrence::IanaZone::load(zone).unwrap().as_zone();
            schedule.plan_in(zone, row.policy)
        }
        #[cfg(not(feature = "iana"))]
        _ => unreachable!(),
    }
    .unwrap()
}

/// The periods visited: index, COUNT used before it and start.
#[derive(Default)]
struct Marks(Vec<(i64, i64, i64)>);
impl Reached for Marks {
    fn reached<S: Instants, I>(&mut self, period: i64, used: i64, start: i64, _: &Retained<S, I>) {
        self.0.push((period, used, start));
    }
}

fn list(found: Retained) -> Vec<i64> {
    match found {
        Retained::Point(t) => t.into_iter().collect(),
        Retained::Page(set) => set.into_iter().collect(),
        Retained::Spans(_) => unreachable!("no search for spans"),
    }
}

/// The search that a query makes, and what it finds from a restart.
fn chosen(
    plan: &Plan,
    restart: (i64, i64),
    window: Range<i64>,
    cap: usize,
) -> (Result<Vec<i64>, Error>, Marks) {
    let mut marks = Marks::default();
    let found = plan.collect_from(restart, &mut marks, window, cap, usize::MAX);
    (found.map(list), marks)
}

fn scan(plan: &Plan, Range { start: lo, end: hi }: Range<i64>, cap: usize) -> Option<Scan<'_, ()>> {
    let (rule, seed) = (
        plan.schedule.rule.as_ref().unwrap(),
        plan.schedule.start.unwrap(),
    );
    // No row has a floating or DATE UNTIL.
    let stop = match rule.until {
        Some(Until::Utc(t)) => hi.min(t.0 + 1),
        Some(_) => unreachable!(),
        None => hi,
    };
    (lo < stop).then(|| Scan::new(plan, rule, seed, lo..stop, END, cap, ()))
}

/// Whether a search from DTSTART, far from a change, uses the offsets there.
fn near(plan: &Plan) -> bool {
    #[cfg(feature = "iana")]
    {
        let (rule, seed) = (&plan.schedule.rule, plan.schedule.start.unwrap());
        plan.near(rule.as_ref().unwrap(), seed, seed).is_some()
    }
    #[cfg(not(feature = "iana"))]
    {
        let _ = plan;
        false
    }
}

/// The same search in its general form.
fn general(plan: &Plan, window: Range<i64>, cap: usize) -> (Result<Vec<i64>, Error>, Marks) {
    let (mut out, mut marks) = (Retained::new(cap), Marks::default());
    let mut budget = Budget(usize::MAX);
    out.preload(&plan.extra, window.clone(), cap, &mut budget)
        .unwrap();
    if let Some(mut scan) = scan(plan, window, cap) {
        scan.candidates = Candidates::Product(date(scan.seed / DAY));
        scan.seek = Seek::First;
        if let Err(e) = scan.run((0, 0), &mut budget, &mut out, &mut marks) {
            return (Err(e), marks);
        }
    }
    (Ok(list(out)), marks)
}

/// Before, at and just after DTSTART, around both sides of the change in
/// March, off every grid, and after the end of most counted rules.
const STARTS: [(&str, i64); 13] = [
    ("20240101T000000Z", 0),
    ("20240215T013000Z", 0),
    ("20240215T063000Z", 1),
    ("20240222T013000Z", 0),
    ("20240310T063000Z", 0),
    ("20240310T070000Z", 0),
    ("20240311T112233Z", 0),
    ("20240401T000000Z", 0),
    ("20240712T000000Z", 0),
    ("20270301T000000Z", 0),
    ("20300601T000000Z", 0),
    ("20330101T000000Z", 0),
    ("20350301T000000Z", 0),
];
const SIZES: [(i64, usize); 5] = [(1, 1), (9, 2), (9, 100), (100, 7), (800, 50)];

fn windows() -> impl Iterator<Item = (Range<i64>, usize)> {
    STARTS.into_iter().flat_map(|(text, more)| {
        let lo = text.parse::<Instant>().unwrap().0 + more;
        SIZES.map(|(days, cap)| (lo..lo + days * DAY, cap))
    })
}

fn check(row: &Row, dates: bool) {
    let plan = plan(row, dates);
    let case = format!("{} {} dates={dates}", row.zone, row.rule);
    let mode = scan(&plan, 0..END, 1).unwrap();
    assert_eq!(
        name(mode.candidates, mode.seek, near(&plan)),
        row.mode,
        "{case}"
    );
    // Cursors of other rules hold no restart.
    let restarts = mode.rule.count.is_some() && !matches!(mode.seek, Seek::Ranked);
    for (window, cap) in windows() {
        let case = format!("{case} window={window:?} cap={cap}");
        let (expected, marks) = general(&plan, window.clone(), cap);
        let (got, _) = chosen(&plan, (0, 0), window.clone(), cap);
        assert_eq!(got, expected, "{case}");
        // Every period that a cursor may name for this lower bound.
        let low = window.start + mode.min;
        for (index, used, _) in marks.0.into_iter().filter(|m| restarts && m.2 <= low) {
            let (got, seen) = chosen(&plan, (index, used), window.clone(), cap);
            assert_eq!(got, expected, "{case} from {index}");
            let first = seen.0.first().map_or(index, |mark| mark.0);
            assert!(first >= index, "{case} from {index} restarted at {first}");
        }
    }
}

#[test]
fn every_mode_matches_the_general_evaluator() {
    for row in UTC_ROWS.iter().chain(TABLE_ROWS).chain(IANA_ROWS) {
        check(row, false);
        check(row, true);
    }
}

#[cfg(feature = "iana")]
#[test]
fn every_mode_has_a_row() {
    let covered: BTreeSet<_> = UTC_ROWS
        .iter()
        .chain(TABLE_ROWS)
        .chain(IANA_ROWS)
        .map(|row| row.mode)
        .collect();
    let mut named = BTreeSet::new();
    let mut candidates = Some(Candidates::Tick);
    while let Some(c) = candidates {
        let mut seek = Some(Seek::Ranked);
        while let Some(s) = seek {
            named.extend([false, true].map(|near| name(c, s, near)));
            // Without a wildcard, so that a new form does not compile until an
            // earlier one leads to it.
            seek = match s {
                Seek::Ranked => Some(Seek::Window),
                Seek::Window => Some(Seek::Cycle(1)),
                Seek::Cycle(_) => Some(Seek::Uniform),
                Seek::Uniform => Some(Seek::First),
                Seek::First => None,
            };
        }
        candidates = match c {
            Candidates::Tick => Some(Candidates::Cycle(1)),
            Candidates::Cycle(_) => Some(Candidates::Product(date(0))),
            Candidates::Product(_) => None,
        };
    }
    named.remove("never chosen");
    assert_eq!(covered, named);
}

/// A filter that admits every step and a COUNT that never runs out make an
/// equal rule test each step from DTSTART.
#[test]
fn elapsed_rules_match_a_test_of_every_step() {
    let mut zones = vec![TABLE];
    if cfg!(feature = "iana") {
        zones.push("America/New_York");
    }
    for zone in zones {
        for rule in ELAPSED {
            let mut every = format!("{rule};BYMONTH=1,2,3,4,5,6,7,8,9,10,11,12");
            if !rule.contains("COUNT") {
                every += ";COUNT=2147483647";
            }
            for dates in [false, true] {
                let build = |rule| plan(&row("", zone, REAL, NIGHT, rule), dates);
                let (fast, slow) = (build(rule), build(&every));
                for (window, cap) in windows() {
                    let (got, _) = chosen(&fast, (0, 0), window.clone(), cap);
                    let (expected, _) = chosen(&slow, (0, 0), window.clone(), cap);
                    assert_eq!(
                        got, expected,
                        "{zone} {rule} dates={dates} {window:?} cap={cap}"
                    );
                }
            }
        }
    }
}
