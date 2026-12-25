//! The recipe of docs/stored-index.md against a full recompute.
//!
//! [`Index`] is the recipe. The simulation keeps its own log of what each
//! schedule has handled, so a wrong cursor in the recipe cannot also be in the
//! expected values. It asks for the full recompute twice: after the logged
//! cursors, and after the clock for rows with nothing due.
use occura::recurrence::{
    cron::{Cron, Dialect},
    Context, Gap, IanaZone, Instant, Limits, Next, Overlap, Profile, Schedule, Transition, Zone,
};
use occura_host::{
    open, versions, After, Answers, Effort, Format, NamedPolicy, Rows, Status, Stop,
};
use proptest::prelude::*;

const DAY: i64 = 86_400;
const HOUR: i64 = 3_600;
const WORK: u32 = 1_000_000;
/// 2027-03-10T00:00:00Z. New York changes on the 14th, London on the 28th and
/// Lord Howe on 4 April.
const T0: i64 = 1_804_636_800;

/// The columns of a row, as the host API takes them.
#[derive(Debug, Clone, PartialEq)]
struct Spec {
    format: &'static str,
    text: String,
    start: Option<&'static str>,
    zone: Option<&'static str>,
    policy: Option<&'static str>,
}

/// Status, reason and instant, as a batch call writes them.
type Answer = (u32, u32, i64);

fn answer(result: Result<i64, Stop>) -> Answer {
    match result {
        Ok(t) => (0, 0, t),
        Err(stop) => (stop.status.code(), stop.detail.code(), 0),
    }
}

/// Zone data that answers depend on.
#[derive(Debug, Clone)]
enum Zones {
    /// The host API with its bundled data. One build has only one version.
    Bundled,
    /// The core API with a caller's snapshot, which the host API cannot take.
    Table(Zone),
}

impl Zones {
    fn version(&self) -> String {
        match self {
            Self::Bundled => versions().tzdb,
            Self::Table(zone) => zone.version().into(),
        }
    }

    /// One row, for an insertion, a fire or an edit.
    fn next(&self, s: &Spec, after: i64) -> Answer {
        answer(match self {
            Self::Bundled => bundled_next(s, after),
            Self::Table(zone) => table_next(zone, s, after),
        })
    }

    /// Many rows, for an upgrade and for the expected values. A batch call
    /// attempts at most `limit` rows.
    fn next_each(&self, specs: &[&Spec], after: After, limit: u32) -> Vec<Answer> {
        if let Self::Table(zone) = self {
            let at = |i: usize| match after {
                After::All(t) => t,
                After::Each(ts) => ts[i],
            };
            let rows = specs.iter().enumerate();
            return rows
                .map(|(i, s)| answer(table_next(zone, s, at(i))))
                .collect();
        }
        let n = specs.len();
        let format: Vec<_> = specs.iter().map(|s| s.format).collect();
        let text: Vec<_> = specs.iter().map(|s| s.text.as_str()).collect();
        let start: Vec<_> = specs.iter().map(|s| s.start).collect();
        let zone: Vec<_> = specs.iter().map(|s| s.zone).collect();
        let policy: Vec<_> = specs.iter().map(|s| s.policy).collect();
        let length = vec![None; n];
        let (mut status, mut reason, mut unix) = (vec![777; n], vec![777; n], vec![777; n]);
        let mut out = Answers {
            status: &mut status,
            reason: &mut reason,
            unix: &mut unix,
        };
        let effort = Effort {
            row: WORK,
            call: u64::from(WORK) * u64::from(limit),
        };
        let rows = Rows::new(&format, &text, &start, &zone, &policy, &length).unwrap();
        let rest = (n > limit as usize).then_some(limit as usize);
        assert_eq!(rows.next(0..n, after, effort, &mut out), Ok(rest));
        (0..n).map(|i| (status[i], reason[i], unix[i])).collect()
    }
}

fn bundled_next(s: &Spec, after: i64) -> Result<i64, Stop> {
    let format = Format::from_name(s.format)?;
    let policy = s.policy.map(NamedPolicy::from_name).transpose()?;
    open(format, &s.text, s.start, s.zone, policy, None)?.next(after, WORK)
}

fn context(zone: &Zone, policy: Option<&str>) -> Context {
    let context = Context::new(zone.clone(), Profile::Rfc5545V1);
    match policy {
        None => context,
        Some("literal-clock") => Context::new(zone.clone(), Profile::LiteralClockV1),
        Some("reject") => context.with_gap(Gap::Error).with_overlap(Overlap::Error),
        Some(other) => panic!("{other}"),
    }
}

fn table_next(zone: &Zone, s: &Spec, after: i64) -> Result<i64, Stop> {
    let after = Instant::from_unix(after)?;
    let next = if s.format == "rrule-fragment" {
        let plan = context(zone, s.policy).compile(&Schedule::parse(&s.text)?)?;
        plan.next(after, WORK as usize)?
    } else {
        assert_eq!(s.format, "cron-kubernetes");
        let policy = s.policy.map(|p| context(zone, Some(p)).policy());
        let plan = Cron::parse(Dialect::Kubernetes, &s.text)?.compile_in(zone.clone(), policy)?;
        plan.next(after, WORK as usize)?
    };
    match next {
        Next::At(t) => Ok(t.unix_seconds()),
        Next::KnownEmpty => Err(stop(Status::KnownEmpty)),
        Next::Exhausted => Err(stop(Status::Exhausted)),
    }
}

/// `Stop` cannot be built outside its crate, so take it from a call.
fn stop(status: Status) -> Stop {
    let text = match status {
        Status::KnownEmpty => "DTSTART:20270101T000000Z\nEXDATE:20270101T000000Z",
        _ => "DTSTART:20270101T000000Z\nRRULE:FREQ=DAILY;COUNT=1",
    };
    let handle = open(Format::RruleFragment, text, None, None, None, None).unwrap();
    let stop = handle.next(T0, WORK).unwrap_err();
    assert_eq!(stop.status, status);
    stop
}

// ---------------------------------------------------------------- the recipe

#[derive(Debug, Clone)]
struct Row {
    spec: Spec,
    cursor: i64,
    next: Answer,
    version: String,
}

#[derive(Debug, Default)]
struct Index(Vec<Row>);

/// How a version change finds the rows to compute.
#[derive(Debug, Clone, Copy)]
enum Upgrade {
    All,
    /// Skip a row if `compare_zone` finds no difference up to its next time.
    Compare,
}

impl Index {
    fn put(&mut self, zones: &Zones, i: usize, spec: Spec, cursor: i64) {
        let row = Row {
            next: zones.next(&spec, cursor),
            version: zones.version(),
            spec,
            cursor,
        };
        if i == self.0.len() {
            self.0.push(row);
        } else {
            self.0[i] = row;
        }
    }

    fn due(&self, now: i64) -> Vec<usize> {
        let due = |r: &Row| r.next.0 == 0 && r.next.2 <= now;
        (0..self.0.len()).filter(|&i| due(&self.0[i])).collect()
    }

    /// Run the stored occurrence and advance from it, however late it is.
    fn fire(&mut self, zones: &Zones, i: usize) -> i64 {
        let fired = self.0[i].next.2;
        self.put(zones, i, self.0[i].spec.clone(), fired);
        fired
    }

    /// Drop everything that is due and advance from the clock.
    fn skip(&mut self, zones: &Zones, i: usize, now: i64) {
        self.put(zones, i, self.0[i].spec.clone(), now);
    }

    fn edit(&mut self, zones: &Zones, i: usize, spec: Spec, now: i64) {
        let cursor = self.0[i].cursor.max(now);
        self.put(zones, i, spec, cursor);
    }

    /// Compute stale rows from their own cursors, a few in each step. The
    /// versions alone say what is left. A batch call stops after two rows and
    /// the third stays stale. Returns how many rows it computed.
    fn upgrade(&mut self, old: &Zones, new: &Zones, how: Upgrade) -> usize {
        let mut computed = 0;
        loop {
            let stale = |r: &Row| r.version != new.version();
            let rows = (0..self.0.len()).filter(|&i| stale(&self.0[i]));
            let rows: Vec<usize> = rows.take(3).collect();
            if rows.is_empty() {
                return computed;
            }
            let (compute, keep): (Vec<usize>, Vec<usize>) = rows
                .iter()
                .partition(|&&i| matches!(how, Upgrade::All) || affected(old, new, &self.0[i]));
            let specs: Vec<_> = compute.iter().map(|&i| &self.0[i].spec).collect();
            let cursors: Vec<_> = compute.iter().map(|&i| self.0[i].cursor).collect();
            let answers = new.next_each(&specs, After::Each(&cursors), 2);
            for (i, next) in compute.into_iter().zip(answers) {
                if next.0 != Status::NotAttempted.code() {
                    self.0[i].next = next;
                    self.0[i].version = new.version();
                    computed += 1;
                }
            }
            for i in keep {
                self.0[i].version = new.version();
            }
        }
    }
}

/// Whether the next time can differ. Any doubt counts as a difference.
fn affected(old: &Zones, new: &Zones, row: &Row) -> bool {
    let (Zones::Table(old), Zones::Table(new)) = (old, new) else {
        return true;
    };
    // compare_zone takes RRULE schedules, and there is a window only if there
    // is a next time to end it.
    if row.spec.format != "rrule-fragment" || row.next.0 != 0 {
        return true;
    }
    let at = |t| Instant::from_unix(t).unwrap();
    let window = at(row.cursor + 1)..at(row.next.2 + 1);
    let schedule = Schedule::parse(&row.spec.text).unwrap();
    let context = context(old, row.spec.policy);
    match context.compare_zone(&schedule, new.clone(), window, Limits::default()) {
        Ok(diff) => !(diff.added.is_empty() && diff.removed.is_empty()),
        Err(_) => true,
    }
}

// ------------------------------------------------------------ the simulation

#[derive(Debug, Clone)]
enum Op {
    /// Move the clock. Negative steps are corrections.
    Wait(i64),
    /// Move the clock forward to the next time of a row, exactly.
    WaitFor(usize),
    /// Fire one of the due rows, and so leave the others late.
    Fire(usize),
    FireAll,
    Skip(usize),
    Edit(usize, Spec),
    Upgrade(Upgrade),
}

/// What the scheduler has really handled, kept apart from the index.
struct Log {
    specs: Vec<Spec>,
    cursors: Vec<i64>,
    now: i64,
}

fn check(index: &Index, log: &Log, zones: &Zones, step: &dyn std::fmt::Debug) -> Vec<Answer> {
    let specs: Vec<_> = log.specs.iter().collect();
    let stored: Vec<_> = index.0.iter().map(|r| r.next).collect();
    let full = zones.next_each(&specs, After::Each(&log.cursors), u32::MAX);
    assert_eq!(stored, full, "after {step:?}");
    // Statuses 0 to 2 are answers. The rest can depend on the cursor.
    let fresh = zones.next_each(&specs, After::All(log.now), u32::MAX);
    for (i, &(status, _, t)) in stored.iter().enumerate() {
        if status <= 2 && (status != 0 || t > log.now) && log.cursors[i] <= log.now {
            assert_eq!(stored[i], fresh[i], "row {i} from the clock after {step:?}");
        }
    }
    let cursors: Vec<_> = index.0.iter().map(|r| r.cursor).collect();
    assert_eq!(cursors, log.cursors, "after {step:?}");
    full
}

fn run(specs: Vec<Spec>, ops: Vec<Op>, worlds: [Zones; 2]) {
    let mut world = 0;
    let mut index = Index::default();
    for (i, spec) in specs.iter().enumerate() {
        index.put(&worlds[0], i, spec.clone(), T0);
    }
    let mut log = Log {
        cursors: vec![T0; specs.len()],
        specs,
        now: T0,
    };
    let mut full = check(&index, &log, &worlds[0], &"the start");
    for op in ops {
        let zones = &worlds[world];
        let due = |a: &Answer| a.0 == 0 && a.2 <= log.now;
        let due: Vec<_> = (0..full.len()).filter(|&i| due(&full[i])).collect();
        assert_eq!(index.due(log.now), due, "before {op:?}");
        let pick = |k: usize| due.get(k % due.len().max(1)).copied();
        match &op {
            Op::Wait(seconds) => log.now += seconds,
            Op::WaitFor(k) => log.now = log.now.max(full[k % full.len()].2),
            Op::Fire(k) => {
                if let Some(i) = pick(*k) {
                    assert_eq!(index.fire(zones, i), full[i].2);
                    log.cursors[i] = full[i].2;
                }
            }
            Op::FireAll => {
                for i in due {
                    assert_eq!(index.fire(zones, i), full[i].2);
                    log.cursors[i] = full[i].2;
                }
            }
            Op::Skip(k) => {
                if let Some(i) = pick(*k) {
                    index.skip(zones, i, log.now);
                    log.cursors[i] = log.now;
                }
            }
            Op::Edit(k, spec) => {
                let i = k % log.specs.len();
                index.edit(zones, i, spec.clone(), log.now);
                log.cursors[i] = log.cursors[i].max(log.now);
                log.specs[i] = spec.clone();
            }
            Op::Upgrade(how) => {
                if let Zones::Bundled = zones {
                    // The data cannot change, so pretend that another build
                    // wrote the rows and got other answers.
                    for row in &mut index.0 {
                        row.version = "another build".into();
                        row.next = (0, 0, row.cursor + 1);
                    }
                }
                world = 1 - world;
                index.upgrade(zones, &worlds[world], *how);
            }
        }
        full = check(&index, &log, &worlds[world], &op);
    }
}

// ----------------------------------------------------------------- generators

fn config(cases: u32) -> ProptestConfig {
    let mut config = ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::default()
    };
    // PROPTEST_CASES still raises the number of cases.
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = cases;
    }
    config
}

fn rule() -> impl Strategy<Value = String> {
    let count = prop_oneof![2 => Just(None), 1 => (1u32..12).prop_map(Some)];
    let frequency = prop_oneof![
        3 => Just("DAILY"), 2 => Just("WEEKLY"), 1 => Just("MONTHLY"), 1 => Just("HOURLY"),
    ];
    (frequency, 1u32..4, count).prop_map(|(frequency, interval, count)| {
        let count = count.map_or(String::new(), |n| format!(";COUNT={n}"));
        format!("FREQ={frequency};INTERVAL={interval}{count}")
    })
}

fn cron() -> impl Strategy<Value = String> {
    let day = prop_oneof![
        Just("* * *"),
        Just("* * 1-5"),
        Just("*/3 * *"),
        Just("* * 0")
    ];
    let hour = prop_oneof![
        2 => (0u32..24).prop_map(|h| h.to_string()),
        2 => (1u32..3).prop_map(|h| h.to_string()),
        1 => Just("*/6".into()),
    ];
    (0u32..60, hour, day).prop_map(|(minute, hour, day)| format!("{minute} {hour} {day}"))
}

fn bundled_spec() -> impl Strategy<Value = Spec> {
    let zone = prop_oneof![
        Just("America/New_York"),
        Just("Europe/London"),
        Just("Australia/Lord_Howe"),
    ];
    let policy = prop_oneof![
        4 => Just(None),
        1 => Just(Some("literal-clock")),
        1 => Just(Some("skip-later")),
        2 => Just(Some("reject")),
    ];
    let start = prop_oneof![
        Just("20270301T013000"),
        Just("20270310T023000"),
        Just("20270312T090000"),
    ];
    let format = prop_oneof![Just("cron-kubernetes"), Just("cron-vixie")];
    prop_oneof![
        3 => (rule(), start, zone.clone(), policy.clone()).prop_map(|(text, start, zone, policy)| {
            Spec { format: "rrule-value", text, start: Some(start), zone: Some(zone), policy }
        }),
        3 => (format, cron(), proptest::option::of(zone), policy).prop_map(
            |(format, text, zone, policy)| Spec { format, text, start: None, zone, policy }
        ),
        // Missing on 14 March.
        2 => Just(Spec {
            format: "cron-kubernetes",
            text: "30 2 * * *".into(),
            start: None,
            zone: Some("America/New_York"),
            policy: Some("reject"),
        }),
        1 => rule().prop_map(|text| Spec {
            format: "rrule-value",
            text,
            start: Some("20270310T060000Z"),
            zone: None,
            policy: None,
        }),
        1 => prop_oneof![
            Just(("rrule-fragment", "DTSTART:20270310T060000Z\nEXDATE:20270310T060000Z", None)),
            Just(("cron-kubernetes", "0 25 * * *", None)),
            Just(("cron-kubernetes", "0 9 * * *", Some("Nowhere/Else"))),
        ].prop_map(|(format, text, zone)| Spec {
            format,
            text: text.into(),
            start: None,
            zone,
            policy: None,
        }),
    ]
}

fn table_spec() -> impl Strategy<Value = Spec> {
    let policy = prop_oneof![
        3 => Just(None),
        1 => Just(Some("literal-clock")),
        1 => Just(Some("reject")),
    ];
    let start = (10u32..14, 0u32..24, prop_oneof![Just(0u32), Just(30)]);
    let fragment = (start, rule()).prop_map(|((day, hour, minute), rule)| {
        let text = format!("DTSTART;TZID=Test:202703{day}T{hour:02}{minute:02}00\nRRULE:{rule}");
        ("rrule-fragment", text)
    });
    let cron = cron().prop_map(|text| ("cron-kubernetes", text));
    // Missing or repeated if the first change is at 02:00. See `changes`.
    let faulty = Just(("cron-kubernetes", "15 1,2 * * *".into()));
    prop_oneof![
        5 => (prop_oneof![2 => fragment, 1 => cron], policy),
        1 => (faulty, Just(Some("reject"))),
    ]
    .prop_map(|((format, text), policy)| Spec {
        format,
        text,
        start: None,
        zone: Some("Test"),
        policy,
    })
}

fn op(spec: impl Strategy<Value = Spec>) -> impl Strategy<Value = Op> {
    prop_oneof![
        5 => (0..6 * DAY).prop_map(Op::Wait),
        2 => any::<usize>().prop_map(Op::WaitFor),
        1 => (-HOUR..0).prop_map(Op::Wait),
        4 => any::<usize>().prop_map(Op::Fire),
        4 => Just(Op::FireAll),
        2 => any::<usize>().prop_map(Op::Skip),
        2 => (any::<usize>(), spec).prop_map(|(k, spec)| Op::Edit(k, spec)),
        1 => Just(Op::Upgrade(Upgrade::All)),
        1 => Just(Op::Upgrade(Upgrade::Compare)),
    ]
}

/// A zone named Test that changes on two days, counted from `T0`.
fn table(version: &str, changes: [(i64, i32); 2]) -> Zone {
    let changes = changes.map(|(hours, offset)| Transition {
        at: Instant::from_unix(T0 + hours * HOUR).unwrap(),
        offset,
    });
    Zone::new("Test", version, 0, &changes).unwrap()
}

fn changes() -> impl Strategy<Value = [(i64, i32); 2]> {
    let offset = || prop_oneof![Just(-3600), Just(0), Just(1800), Just(3600), Just(7200)];
    let first = prop_oneof![24i64..192, (1i64..8).prop_map(|day| day * 24 + 2)];
    (first, offset(), 240i64..480, offset()).prop_map(|(a, x, b, y)| [(a, x), (b, y)])
}

proptest! {
    #![proptest_config(config(48))]

    #[test]
    fn index_equals_batch_recompute(
        specs in prop::collection::vec(bundled_spec(), 1..8),
        ops in prop::collection::vec(op(bundled_spec()), 1..40),
    ) {
        run(specs, ops, [Zones::Bundled, Zones::Bundled]);
    }

    #[test]
    fn index_survives_a_change_of_zone_snapshot(
        specs in prop::collection::vec(table_spec(), 1..8),
        ops in prop::collection::vec(op(table_spec()), 1..40),
        v1 in changes(),
        v2 in changes(),
    ) {
        run(specs, ops, [Zones::Table(table("v1", v1)), Zones::Table(table("v2", v2))]);
    }
}

// ------------------------------------------------------ results by hand

fn nine_in_new_york() -> Spec {
    Spec {
        format: "cron-kubernetes",
        text: "0 9 * * *".into(),
        start: None,
        zone: Some("America/New_York"),
        policy: None,
    }
}

/// 09:00 in New York is 14:00 UTC through 13 March and 13:00 from the 14th.
#[test]
fn late_fires() {
    let zones = Zones::Bundled;
    let mut index = Index::default();
    index.put(&zones, 0, nine_in_new_york(), T0 + 2 * DAY);
    let now = T0 + 4 * DAY + 20 * HOUR;
    let fired = [(); 3].map(|()| index.fire(&zones, 0) - T0);
    let expected = [
        2 * DAY + 14 * HOUR,
        3 * DAY + 14 * HOUR,
        4 * DAY + 13 * HOUR,
    ];
    assert_eq!(fired, expected);
    assert!(index.due(now).is_empty());
    let next = T0 + 5 * DAY + 13 * HOUR;
    assert_eq!(index.0[0].next, (0, 0, next));
    assert!(index.due(next - 1).is_empty());
    assert_eq!(index.due(next), [0]);

    // The other choice: one skip, with the missed times from `between`.
    index.put(&zones, 0, nine_in_new_york(), T0 + 2 * DAY);
    let handle = open(
        Format::CronKubernetes,
        "0 9 * * *",
        None,
        Some("America/New_York"),
        None,
        None,
    )
    .unwrap();
    let cursor = index.0[0].cursor;
    let missed = handle.between(cursor + 1, now + 1, 100, WORK).unwrap();
    assert_eq!(missed.items, expected.map(|t| T0 + t));
    index.skip(&zones, 0, now);
    assert_eq!(index.0[0].next, (0, 0, T0 + 5 * DAY + 13 * HOUR));
}

/// A query that ran out of effort after a fire has a status and no next time.
/// The row keeps its new cursor, and the same query with more effort answers.
#[test]
fn retry_after_a_fault() {
    let s = nine_in_new_york();
    let handle = open(Format::CronKubernetes, &s.text, None, s.zone, None, None).unwrap();
    let fired = T0 + 14 * HOUR;
    let stop = handle.next(fired, 0).unwrap_err();
    assert_eq!(stop.status, Status::BudgetExceeded);
    let mut index = Index(vec![Row {
        spec: s.clone(),
        cursor: fired,
        next: answer(Err(stop)),
        version: Zones::Bundled.version(),
    }]);
    assert!(index.due(fired + 9 * DAY).is_empty());
    index.put(&Zones::Bundled, 0, s, index.0[0].cursor);
    assert_eq!(index.0[0].next, (0, 0, fired + DAY));
}

/// Daily at 09:00 local. The offset is 0 in v1. In v2 it is one hour from
/// noon UTC on the first day, so 09:00 is then 08:00 UTC.
#[test]
fn a_new_snapshot_moves_the_next_time() {
    let v1 = Zones::Table(Zone::new("Test", "v1", 0, &[]).unwrap());
    let change = Transition {
        at: Instant::from_unix(T0 + 12 * HOUR).unwrap(),
        offset: 3600,
    };
    let v2 = Zones::Table(Zone::new("Test", "v2", 0, &[change]).unwrap());
    let daily = Spec {
        format: "rrule-fragment",
        text: "DTSTART;TZID=Test:20270310T090000\nRRULE:FREQ=DAILY".into(),
        start: None,
        zone: Some("Test"),
        policy: None,
    };
    for (how, computed) in [(Upgrade::All, 2), (Upgrade::Compare, 1)] {
        let mut index = Index::default();
        index.put(&v1, 0, daily.clone(), T0);
        index.put(&v1, 1, daily.clone(), T0);
        assert_eq!(index.fire(&v1, 1), T0 + 9 * HOUR);
        assert_eq!(index.0[1].next.2, T0 + DAY + 9 * HOUR);
        assert_eq!(index.upgrade(&v1, &v2, how), computed);
        assert_eq!(index.0[0].next.2, T0 + 9 * HOUR);
        assert_eq!(index.0[1].next.2, T0 + DAY + 8 * HOUR);

        // The next occurrence runs under v2 and v1 returns. The same local
        // 09:00 is now an hour after the cursor, so it comes once more.
        assert_eq!(index.fire(&v2, 1), T0 + DAY + 8 * HOUR);
        index.upgrade(&v2, &v1, how);
        assert_eq!(index.0[1].next.2, T0 + DAY + 9 * HOUR);
    }
}

/// A row that stopped on a status is computed again as well. The offset of v1
/// goes from 0 to one hour at 09:00 on the second day, so that 09:00 is missing.
#[test]
fn a_new_snapshot_starts_and_stops_a_row() {
    let change = Transition {
        at: Instant::from_unix(T0 + DAY + 9 * HOUR).unwrap(),
        offset: 3600,
    };
    let v1 = Zones::Table(Zone::new("Test", "v1", 0, &[change]).unwrap());
    let v2 = Zones::Table(Zone::new("Test", "v2", 0, &[]).unwrap());
    let daily = Spec {
        format: "rrule-fragment",
        text: "DTSTART;TZID=Test:20270310T090000\nRRULE:FREQ=DAILY".into(),
        start: None,
        zone: Some("Test"),
        policy: Some("reject"),
    };
    let missing = (Status::MissingTime.code(), 0, 0);
    for how in [Upgrade::All, Upgrade::Compare] {
        let mut index = Index::default();
        index.put(&v1, 0, daily.clone(), T0);
        assert_eq!(index.fire(&v1, 0), T0 + 9 * HOUR);
        assert_eq!(index.0[0].next, missing);
        assert_eq!(index.upgrade(&v1, &v2, how), 1);
        assert_eq!(index.0[0].next, (0, 0, T0 + DAY + 9 * HOUR));
        assert_eq!(index.upgrade(&v2, &v1, how), 1);
        assert_eq!(index.0[0].next, missing);
    }
}

/// The page warns of this. Daily at 09:00 local, computed at 08:30 UTC with an
/// offset of 0. New data has an hour from 01:00 UTC, so 09:00 was at 08:00.
#[test]
fn a_new_snapshot_can_move_an_occurrence_before_the_cursor() {
    let change = Transition {
        at: Instant::from_unix(T0 + HOUR).unwrap(),
        offset: 3600,
    };
    let v1 = Zones::Table(Zone::new("Test", "v1", 0, &[]).unwrap());
    let v2 = Zones::Table(Zone::new("Test", "v2", 0, &[change]).unwrap());
    let daily = Spec {
        zone: Some("Test"),
        ..nine_in_new_york()
    };
    let mut index = Index::default();
    index.put(&v1, 0, daily, T0 + 8 * HOUR + HOUR / 2);
    assert_eq!(index.0[0].next.2, T0 + 9 * HOUR);
    index.upgrade(&v1, &v2, Upgrade::All);
    assert_eq!(index.0[0].next.2, T0 + DAY + 8 * HOUR);
}

/// The version that a zone row stores is the one its plan was compiled with.
#[test]
fn versions_of_the_bundled_data() {
    let zone = IanaZone::load("America/New_York").unwrap();
    assert_eq!(versions().tzdb, zone.as_zone().version());
}
