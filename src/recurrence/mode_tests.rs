//! Every way to search a rule against the general evaluator, which starts at
//! DTSTART and expands the BY parts of each period, or tests each step in
//! elapsed time. Both run through the same loop, so this checks how a mode is
//! chosen and where it starts. The loop itself has the independent models.
//!
//! To cover a new mode, add a row that selects it. `every_mode_has_a_row`
//! fails for a mode without one.
use super::*;
use crate::recurrence::{IntoQueryTime, Transition, LITERAL_CLOCK};
use alloc::{format, string::String, vec};

const UTC: &str = "";
const TABLE: &str = "Table";

struct Row {
    mode: &'static str,
    zone: &'static str,
    policy: Policy,
    start: &'static str,
    rule: &'static str,
}
const fn row(
    mode: &'static str,
    zone: &'static str,
    policy: Policy,
    start: &'static str,
    rule: &'static str,
) -> Row {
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
    row("tick rank", UTC, PRE, NIGHT, "FREQ=HOURLY;INTERVAL=7"),
    row("tick rank", UTC, PRE, NIGHT, "FREQ=HOURLY;INTERVAL=7;COUNT=100"),
    row("tick rank", UTC, PRE, NIGHT, "FREQ=WEEKLY;COUNT=9;WKST=SU"),
    row("tick rank", UTC, PRE, NIGHT, "FREQ=DAILY;UNTIL=20240320T013000Z"),
    row("product direct", UTC, PRE, NIGHT, "FREQ=DAILY;BYHOUR=1,2,9"),
    row("product direct", UTC, PRE, NIGHT, "FREQ=MONTHLY;UNTIL=20240615T013000Z"),
    row("days blocks", UTC, PRE, NIGHT, "FREQ=DAILY;BYDAY=TU,TH;COUNT=12"),
    row("days blocks", UTC, PRE, NIGHT, "FREQ=DAILY;INTERVAL=3;BYDAY=TU,TH,SU;COUNT=13"),
    row("product blocks", UTC, PRE, NIGHT, "FREQ=WEEKLY;BYDAY=MO,TH,SA;COUNT=20"),
    row("product blocks", UTC, PRE, NIGHT, "FREQ=WEEKLY;BYDAY=TU,TH;COUNT=1"),
    row("product blocks", UTC, PRE, NIGHT, "FREQ=DAILY;BYHOUR=0,1,9;COUNT=70"),
    row("product blocks", UTC, PRE, NIGHT, "FREQ=MONTHLY;BYMONTHDAY=10,15,20;COUNT=9"),
    row("product blocks", UTC, PRE, NIGHT, "FREQ=DAILY;BYHOUR=1,9;BYSETPOS=1;COUNT=60"),
    row("product blocks", UTC, PRE, NIGHT, "FREQ=YEARLY;COUNT=3"),
    row("product scan", UTC, PRE, MONTH_END, "FREQ=MONTHLY;COUNT=5"),
    row("product scan", UTC, PRE, NIGHT, "FREQ=DAILY;BYMONTH=2,4;COUNT=40"),
    // Near misses of the two shortcuts. The years after 2027 tell them apart.
    row("product scan", UTC, PRE, NIGHT, "FREQ=DAILY;BYDAY=TU,TH;BYHOUR=1,9;COUNT=12"),
    row("product scan", UTC, PRE, NIGHT, "FREQ=DAILY;BYDAY=TU,TH;BYMINUTE=0,30;COUNT=12"),
    row("product scan", UTC, PRE, "20240101T013000", "FREQ=YEARLY;BYYEARDAY=1,366;COUNT=12"),
    row("product scan", UTC, PRE, "20201231T013000", "FREQ=YEARLY;BYWEEKNO=53;COUNT=4"),
    row("product scan", UTC, PRE, "20240229T013000", "FREQ=YEARLY;COUNT=3"),
    row("product scan", UTC, PRE, NIGHT, "FREQ=MONTHLY;BYDAY=3TH,5TH;COUNT=30"),
    row("product scan", UTC, PRE, NIGHT, "FREQ=MONTHLY;BYMONTHDAY=15,29;COUNT=30"),
];

#[rustfmt::skip]
const TABLE_ROWS: &[Row] = &[
    row("tick direct", TABLE, PRE, NIGHT, "FREQ=HOURLY;INTERVAL=5"),
    row("tick direct", TABLE, LIT, NIGHT, "FREQ=DAILY"),
    row("tick scan", TABLE, PRE, NIGHT, "FREQ=HOURLY;INTERVAL=5;COUNT=200"),
    row("product direct", TABLE, LIT, NIGHT, "FREQ=DAILY;BYHOUR=1,2"),
    row("product scan", TABLE, PRE, NIGHT, "FREQ=DAILY;BYDAY=TU,TH,SU;COUNT=15"),
    row("steps rank", TABLE, REAL, NIGHT, "FREQ=MINUTELY;INTERVAL=300"),
    row("steps rank", TABLE, REAL, NIGHT, "FREQ=MINUTELY;INTERVAL=300;COUNT=150"),
    row("steps direct", TABLE, REAL, NIGHT, "FREQ=HOURLY;BYHOUR=1,2,3"),
    row("steps scan", TABLE, REAL, NIGHT, "FREQ=HOURLY;BYHOUR=1,2,3;COUNT=90"),
];

#[cfg(feature = "iana")]
const NEW_YORK: &str = "America/New_York";
#[cfg(feature = "iana")]
#[rustfmt::skip]
const IANA_ROWS: &[Row] = &[
    row("tick direct", NEW_YORK, PRE, NIGHT, "FREQ=HOURLY;INTERVAL=5"),
    row("tick blocks", NEW_YORK, PRE, NIGHT, "FREQ=HOURLY;INTERVAL=5;COUNT=200"),
    row("tick blocks", NEW_YORK, REAL, NIGHT, "FREQ=DAILY;COUNT=40"),
    row("tick blocks", NEW_YORK, PRE, NIGHT, "FREQ=WEEKLY;COUNT=8;WKST=SU"),
    row("tick scan", NEW_YORK, LIT, NIGHT, "FREQ=HOURLY;INTERVAL=5;COUNT=200"),
    row("product direct", NEW_YORK, PRE, NIGHT, "FREQ=MONTHLY;BYDAY=3TH,2SU;BYHOUR=1,2,3"),
    row("days blocks", NEW_YORK, PRE, NIGHT, "FREQ=DAILY;BYDAY=TU,TH,SU;COUNT=15"),
    row("product blocks", NEW_YORK, PRE, NIGHT, "FREQ=DAILY;BYHOUR=1,2,3;COUNT=100"),
    row("product blocks", NEW_YORK, PRE, NIGHT, "FREQ=WEEKLY;BYDAY=TH,SU;BYHOUR=1,2;COUNT=30"),
    row("product scan", NEW_YORK, LIT, NIGHT, "FREQ=DAILY;BYHOUR=1,2,3;COUNT=100"),
    row("steps rank", NEW_YORK, REAL, NIGHT, "FREQ=MINUTELY;INTERVAL=300;COUNT=150"),
    row("steps direct", NEW_YORK, REAL, NIGHT, "FREQ=HOURLY;BYHOUR=1,2,3"),
    row("steps scan", NEW_YORK, REAL, NIGHT, "FREQ=HOURLY;BYHOUR=1,2,3;COUNT=90"),
];
#[cfg(not(feature = "iana"))]
const IANA_ROWS: &[Row] = &[];

fn name(labels: Labels, seek: Seek) -> &'static str {
    // Without a wildcard, so that a new form does not compile without a name.
    match (labels, seek) {
        (Labels::Steps, Seek::Rank) => "steps rank",
        (Labels::Steps, Seek::Direct) => "steps direct",
        (Labels::Steps, Seek::Scan) => "steps scan",
        (Labels::Tick, Seek::Rank) => "tick rank",
        (Labels::Tick, Seek::Direct) => "tick direct",
        (Labels::Tick, Seek::Blocks) => "tick blocks",
        (Labels::Tick, Seek::Scan) => "tick scan",
        (Labels::Days(_), Seek::Blocks) => "days blocks",
        (Labels::Product(_), Seek::Direct) => "product direct",
        (Labels::Product(_), Seek::Blocks) => "product blocks",
        (Labels::Product(_), Seek::Scan) => "product scan",
        (Labels::Steps, Seek::Blocks)
        | (Labels::Days(_), Seek::Rank | Seek::Direct | Seek::Scan)
        | (Labels::Product(_), Seek::Rank) => "never chosen",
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
        UTC => schedule.compile(),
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
            schedule.compile_in(zone, row.policy)
        }
        #[cfg(feature = "iana")]
        zone => {
            let zone = crate::recurrence::IanaZone::load(zone).unwrap().as_zone();
            schedule.compile_in(zone, row.policy)
        }
        #[cfg(not(feature = "iana"))]
        _ => unreachable!(),
    }
    .unwrap()
}

type Marks = Vec<(i64, i64, i64)>;

/// The instants found, up to `cap`, and the periods reported for a restart.
fn run(
    plan: &Plan,
    search: &Search,
    restart: (i64, i64),
    lo: i64,
    hi: i64,
    cap: usize,
) -> (Result<Vec<i64>, Error>, Marks) {
    let mut out = Retained::Page(BTreeSet::new());
    for &t in plan.extra.range(lo..hi).take(cap) {
        out.insert(t, cap);
    }
    let mut marks = vec![];
    let result = plan.scan(
        search,
        restart,
        |index, used, start, _| marks.push((index, used, start)),
        lo..hi,
        cap,
        Budget(usize::MAX),
        &mut out,
    );
    let Retained::Page(set) = out else {
        unreachable!()
    };
    (result.map(|()| set.into_iter().collect()), marks)
}

fn check(row: &Row, dates: bool) {
    let plan = plan(row, dates);
    let mode = plan.search().unwrap();
    let case = format!("{} {} dates={dates}", row.zone, row.rule);
    assert_eq!(name(mode.labels, mode.seek), row.mode, "{case}");
    let mut general = plan.search().unwrap();
    general.seek = Seek::Scan;
    if !matches!(mode.labels, Labels::Steps) {
        general.labels = Labels::Product(date(general.seed / DAY));
    }
    let min = plan.zone.as_ref().map_or(0, |z| z.min);
    let at = |text: &str| text.parse::<Instant>().unwrap().into_query_time().unwrap();
    // Before, at and just after DTSTART, around both sides of the change in
    // March, off every grid, and after the end of most counted rules.
    for lo in [
        at("20240101T000000Z").ceil(),
        at("20240215T013000Z").ceil(),
        at("20240215T063000Z").ceil() + 1,
        at("20240222T013000Z").ceil(),
        at("20240310T063000Z").ceil(),
        at("20240310T070000Z").ceil(),
        at("20240311T112233Z").ceil(),
        at("20240401T000000Z").ceil(),
        at("20240712T000000Z").ceil(),
        at("20270301T000000Z").ceil(),
        at("20300601T000000Z").ceil(),
        at("20330101T000000Z").ceil(),
        at("20350301T000000Z").ceil(),
    ] {
        for (days, cap) in [(1, 1), (9, 2), (9, 100), (100, 7), (800, 50)] {
            let hi = lo + days * DAY;
            let (expected, marks) = run(&plan, &general, (0, 0), lo, hi, cap);
            let (got, _) = run(&plan, &mode, (0, 0), lo, hi, cap);
            assert_eq!(got, expected, "{case} lo={lo} days={days} cap={cap}");
            if !mode.restarts() {
                continue;
            }
            // Every period that a cursor may name for this lower bound.
            for (index, used, _) in marks.into_iter().filter(|m| m.2 <= lo + min) {
                let (got, seen) = run(&plan, &mode, (index, used), lo, hi, cap);
                assert_eq!(got, expected, "{case} lo={lo} cap={cap} from {index}");
                let first = seen.first().map_or(index, |mark| mark.0);
                assert!(first >= index, "{case} lo={lo} restarted at {first}");
            }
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
    let days = Labels::Days(1);
    for labels in [Labels::Steps, Labels::Tick, days, Labels::Product(date(0))] {
        for seek in [Seek::Direct, Seek::Rank, Seek::Blocks, Seek::Scan] {
            named.insert(name(labels, seek));
        }
    }
    named.remove("never chosen");
    assert_eq!(covered, named);
}

/// The labels of the first period that DTSTART clips, for every DTSTART in it.
#[test]
fn the_rank_of_dtstart_matches_a_count_of_the_labels() {
    for rule in [
        "FREQ=WEEKLY;BYDAY=MO,TH;BYHOUR=1,9;BYMINUTE=0,30",
        "FREQ=WEEKLY;BYDAY=MO,TH;BYHOUR=1,9;BYMINUTE=0,30;BYSETPOS=1,3,-1",
    ] {
        let rule = RRule::parse(rule).unwrap();
        let day = 738_000 * DAY;
        let period = Grid::new(&rule, day).period(0).unwrap();
        let product = rule.product(day, date(day / DAY), period).unwrap();
        for t in (period.start - 900..period.start + 7 * DAY + 900).step_by(900) {
            let counted = product.iter().filter(|&label| label < t).count();
            assert_eq!(product.below(t), counted, "{t}");
        }
    }
}
