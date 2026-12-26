#![no_main]
use libfuzzer_sys::fuzz_target;
use occura::recurrence::cron::{Cron, Dialect};
use occura::recurrence::temporal::{Calendar, CronString, Field, Interval, Range, Spec, SpecPlan};
use occura::recurrence::*;

const WORK: usize = 2_000;

/// Fields in the order of the mask bits, with their valid values.
const FIELDS: [(Field, i32, i32); 7] = [
    (Field::Second, 0, 59),
    (Field::Minute, 0, 59),
    (Field::Hour, 0, 23),
    (Field::DayOfMonth, 1, 31),
    (Field::Month, 1, 12),
    (Field::Year, 2000, 2100),
    (Field::DayOfWeek, 0, 6),
];

/// The hand-built zone springs forward an hour here and falls back here.
const FORWARD: i64 = 1_741_485_600;
const BACK: i64 = 1_741_665_600;

/// 1970-01-01T00:00:00Z and 2100-12-31T23:59:59Z.
const EPOCH: i64 = 0;
const LAST: i64 = 4_133_980_799;

/// Mostly near the zone's changes, sometimes at the ends of the domain.
const CURSORS: [i64; 16] = [
    FORWARD - 3600,
    FORWARD - 1,
    FORWARD,
    FORWARD + 1800,
    BACK - 3601,
    BACK - 1,
    BACK,
    BACK + 1800,
    FORWARD - 86_400,
    FORWARD - 3 * 86_400,
    BACK - 86_400,
    FORWARD - 3600,
    LAST - 59,
    LAST - 86_400,
    EPOCH,
    EPOCH - 1,
];

/// Reads zero once the input is used up.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn next(&mut self) -> u8 {
        let Some((&first, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        first
    }
    /// Up to about four days either side of `cursor`.
    fn near(&mut self, cursor: i64) -> Instant {
        let offset = i16::from_le_bytes([self.next(), self.next()]);
        at(cursor + 11 * i64::from(offset))
    }
    /// A range that is usually, but not always, valid for `lo..=hi`.
    fn range(&mut self, lo: i32, hi: i32) -> Range {
        let n = hi - lo + 1;
        let (s, e, t) = (self.next(), self.next(), i32::from(self.next()));
        let start = match s {
            0..=243 => lo + i32::from(s) % n,
            _ if s % 2 == 0 => lo - 1 - i32::from(s) % 3,
            _ => hi + 1 + i32::from(s) % 7,
        };
        let end = match e {
            0..=127 => 0,
            128..=243 => start + i32::from(e - 128) % (hi - start).max(0).saturating_add(1),
            _ => lo - 2 + i32::from(e) % (n + 4),
        };
        let step = if t < 248 { t % 16 } else { -1 - t % 2 };
        Range::new(start, end, step)
    }
    /// A byte selects the base and the fields to replace, each by up to three
    /// ranges. `None` after a rejected range.
    fn calendar(&mut self) -> Option<Calendar> {
        let mask = self.next();
        let mut calendar = if mask & 0x80 != 0 {
            Calendar::daily()
        } else {
            Calendar::new()
        };
        let mut supplied = FIELDS.map(|(field, ..)| calendar.ranges(field).to_vec());
        for (i, &(field, lo, hi)) in FIELDS.iter().enumerate() {
            if mask & (1 << i) == 0 {
                continue;
            }
            let count = match self.next() {
                0..=15 => 0,
                b @ 16..=191 => 1 + usize::from(b >= 176),
                b => 2 + usize::from(b % 2),
            };
            // Years are drawn a little beyond their valid values.
            let (min, max) = if field == Field::Year {
                (1995, 2105)
            } else {
                (lo, hi)
            };
            let ranges: Vec<Range> = (0..count).map(|_| self.range(min, max)).collect();
            calendar = match calendar.with(field, &ranges) {
                Ok(c) => c,
                Err(e) => {
                    assert!(matches!(e, Error::Invalid(_) | Error::InputLimit));
                    return None;
                }
            };
            supplied[i] = ranges;
        }
        for (i, &(field, ..)) in FIELDS.iter().enumerate() {
            assert_eq!(calendar.ranges(field), supplied[i]);
        }
        Some(calendar)
    }
    fn interval(&mut self) -> Option<Interval> {
        let (a, b) = (self.next(), self.next());
        let every = match a {
            0..=3 => 0,
            4..=127 => u64::from(a - 3),
            _ => u64::from(a - 127) * 900,
        };
        let phase = if every < 256 {
            u64::from(b) % (every + 2)
        } else {
            u64::from(b) * (every / 250)
        };
        match Interval::new(every, phase) {
            Ok(i) => {
                assert!(every >= 1 && phase < every);
                assert_eq!((i.every(), i.phase()), (every, phase));
                Some(i)
            }
            Err(e) => {
                assert!(every == 0 || phase >= every);
                assert!(matches!(e, Error::Invalid(_)));
                None
            }
        }
    }
}

fn at(unix: i64) -> Instant {
    Instant::from_unix(unix).unwrap()
}

/// The wall clock `offset` seconds east of UTC.
fn label(t: Instant, offset: i64) -> LocalDateTime {
    let shifted = at(t.unix_seconds() + offset).to_string();
    shifted.strip_suffix('Z').unwrap().parse().unwrap()
}

/// Membership from the public pieces, where each instant has the single label
/// that `offset` gives: UTC, or any zone under `LITERAL_CLOCK`.
fn member(spec: &Spec, t: Instant, offset: fn(Instant) -> i64) -> bool {
    let lower = spec.start().unwrap_or(at(EPOCH));
    let upper = spec.end().map_or(at(LAST), |e| e.min(at(LAST)));
    if t < lower || t > upper {
        return false;
    }
    let local = label(t, offset(t));
    let fields = spec.cron_strings().iter().filter_map(CronString::cron);
    let every = spec.cron_strings().iter().filter_map(CronString::interval);
    let included = local.date().0 <= 2100
        && (spec.calendars().iter().any(|c| c.matches_local(local))
            || fields.into_iter().any(|c| c.matches_local(local)))
        || spec
            .intervals()
            .iter()
            .copied()
            .chain(every)
            .any(|i| (t.unix_seconds() - i.phase() as i64).rem_euclid(i.every() as i64) == 0);
    included && !spec.exclusions().iter().any(|c| c.matches_local(local))
}

/// The documented caps on the intervals of a spec and the items of a page.
const MAX_INTERVALS: usize = 1024;
const MAX_ITEMS: usize = 65_536;
/// Selects the large pages. They are slow, so few inputs reach them.
const LARGE: &[u8] = b"PAGE";

/// Many intervals and a long page. The fuzz task's memory limits are the
/// check on resources: a page of `MAX_ITEMS` needs well under a megabyte.
fn large_page(bytes: &mut Bytes) {
    let mut word = || u16::from_le_bytes([bytes.next(), bytes.next()]);
    let members = 1 + usize::from(word()) % MAX_INTERVALS;
    let items = 1 + usize::from(word()) % MAX_ITEMS;
    // Each interval fires often enough to fill a page, or nearly so.
    let every = 1 + u64::from(word());
    let stride = u64::from(word());
    let mut spec = Spec::new();
    for i in 0..members as u64 {
        let phase = i * stride % every;
        spec = spec.interval(Interval::new(every, phase).unwrap()).unwrap();
    }
    let plan = spec.compile().unwrap();
    let window = at(EPOCH)..at(LAST);
    let limits = Limits {
        // Enough for a fix that charges each hit.
        work: 2 * (members + items),
        items,
    };
    let Some(page) = answer(plan.between(window.clone(), limits), LITERAL_CLOCK) else {
        return;
    };
    assert!(page.items.len() <= items);
    assert!(page.items.windows(2).all(|w| w[0] < w[1]));
    assert!(page.items.iter().all(|t| window.contains(t)));
    if page.more.is_some() {
        assert_eq!(page.items.len(), items);
        assert_eq!(page.items.last().copied(), page.more);
    }
    for &t in [page.items.first(), page.items.last()]
        .into_iter()
        .flatten()
    {
        assert_eq!(plan.matches(t, members), Ok(true), "{t}");
    }
}

/// An answer, or `None` when the query ran out of work, or met a gap or a
/// repeat that the policy rejects.
fn answer<T>(result: Result<T, Error>, policy: Policy) -> Option<T> {
    match result {
        Ok(v) => Some(v),
        Err(Error::BudgetExceeded) => None,
        Err(Error::MissingTime) if policy.gap == Gap::Error => None,
        Err(Error::RepeatedTime) if policy.overlap == Overlap::Error => None,
        Err(e) => panic!("unexpected {e:?}"),
    }
}

struct Query {
    cursor: Instant,
    length: i64,
    items: usize,
}

fn check(
    spec: &Spec,
    plan: &SpecPlan,
    policy: Policy,
    offset: Option<fn(Instant) -> i64>,
    query: &Query,
) {
    let empty = spec.calendars().is_empty()
        && spec.intervals().is_empty()
        && spec.cron_strings().is_empty();
    let lower = spec.start().unwrap_or(at(EPOCH));
    let upper = spec.end().map_or(at(LAST), |e| e.min(at(LAST)));
    let agrees = |t: Instant| {
        if let (Some(offset), Some(got)) = (offset, answer(plan.matches(t, WORK), policy)) {
            assert_eq!(got, member(spec, t, offset), "matches {t}");
        }
    };
    let next = |after: Instant| {
        let next = answer(plan.next(after, WORK), policy);
        if empty {
            assert_eq!(next, Some(Next::KnownEmpty));
        }
        match next {
            Some(Next::At(hit)) => {
                assert!(hit > after);
                assert!(hit >= lower && hit <= upper, "{hit} out of bounds");
                if let Some(got) = answer(plan.matches(hit, WORK), policy) {
                    assert!(got, "successor {hit} is not a member");
                }
                if let Some(offset) = offset {
                    let local = label(hit, offset(hit));
                    assert!(!spec.exclusions().iter().any(|c| c.matches_local(local)));
                    assert!(member(spec, hit, offset), "successor {hit}");
                    // Nothing just after the cursor or just before the hit.
                    for t in [after.unix_seconds() + 1, hit.unix_seconds() - 1] {
                        if t > after.unix_seconds() && t < hit.unix_seconds() {
                            assert!(!member(spec, at(t), offset), "skipped {t}");
                        }
                    }
                }
            }
            Some(Next::KnownEmpty) => assert!(empty),
            _ => {}
        }
        next
    };

    let a = query.cursor;
    agrees(a);
    for t in [spec.start(), spec.end()].into_iter().flatten() {
        agrees(t);
    }
    if let Some(Next::At(hit)) = next(a) {
        agrees(hit);
    }

    let start = a.unix_seconds();
    let window = a..at(start + query.length);
    let limits = Limits {
        work: WORK,
        items: query.items,
    };
    let Some(page) = answer(plan.between(window.clone(), limits), policy) else {
        return;
    };
    assert!(page.items.len() <= query.items);
    assert!(page.items.iter().all(|t| window.contains(t)));
    assert!(page.items.windows(2).all(|w| w[0] < w[1]));
    if let Some(first) = next(at(start - 1)) {
        match page.items.first() {
            Some(&t) => assert_eq!(first, Next::At(t)),
            None => {
                if let Next::At(t) = first {
                    assert!(t >= window.end, "page omits {t}");
                }
            }
        }
    }
    for w in page.items.windows(2) {
        if let Some(n) = next(w[0]) {
            assert_eq!(n, Next::At(w[1]));
        }
    }
    let Some(more) = page.more else {
        return;
    };
    assert_eq!(page.items.len(), query.items);
    assert_eq!(page.items.last(), Some(&more));
    if let Some(rest) = answer(plan.resume(window.clone(), more, limits), policy) {
        assert!(!rest.items.is_empty());
        assert!(rest.items.iter().all(|t| *t > more && window.contains(t)));
        assert!(rest.items.windows(2).all(|w| w[0] < w[1]));
        if let Some(n) = next(more) {
            assert_eq!(n, Next::At(rest.items[0]));
        }
    }
}

/// A cron string reads the same as a `Cron` of the Temporal dialect, and
/// keeps its text.
fn check_string(text: &str) -> Option<CronString> {
    let alone = Cron::parse(Dialect::Temporal, text);
    let parsed = match CronString::parse(text) {
        Ok(parsed) => parsed,
        Err(e) => {
            assert!(matches!(
                e,
                Error::Invalid(_) | Error::Unsupported(_) | Error::InputLimit
            ));
            assert_eq!(alone.err(), Some(e));
            return None;
        }
    };
    assert_eq!(parsed.source(), text);
    assert!(text.contains(parsed.comment()));
    match (parsed.cron(), parsed.interval()) {
        (Some(cron), None) => {
            let alone = alone.unwrap();
            assert_eq!(cron.source(), text);
            assert_eq!(cron.dialect(), Dialect::Temporal);
            assert_eq!(alone.zone_name(), parsed.zone_name());
            assert_eq!(alone.comment(), parsed.comment());
            assert!(parsed.comment().len() <= 200);
            let start = LocalDateTime::new(2025, 3, 9, 1, 0, 0).unwrap();
            if let Ok(Some(label)) = cron.next_local(start, 512) {
                assert!(label > start);
                assert!(cron.matches_local(label) && alone.matches_local(label));
            }
            assert_eq!(cron.compile().is_ok(), parsed.zone_name().is_none());
        }
        (None, Some(interval)) => {
            assert!(text.contains("@every"));
            assert!(matches!(alone, Err(Error::Unsupported(_))));
            assert!(interval.every() >= 1 && interval.phase() < interval.every());
            assert_eq!(parsed.zone_name(), None);
        }
        _ => panic!("neither fields nor an interval"),
    }
    Some(parsed)
}

fuzz_target!(|data: &[u8]| {
    if let Some(rest) = data.strip_prefix(LARGE) {
        large_page(&mut Bytes(rest));
        return;
    }
    let mut bytes = Bytes(data);
    let counts = bytes.next();
    let flags = bytes.next();
    let selector = bytes.next();
    let cursor = CURSORS[usize::from(bytes.next()) % CURSORS.len()];
    let explicit = selector.checked_sub(1).map(|b| Policy {
        gap: [
            Gap::Skip,
            Gap::ShiftForward,
            Gap::ShiftBackward,
            Gap::Transition,
            Gap::Error,
        ][usize::from(b % 5)],
        overlap: [
            Overlap::Both,
            Overlap::Earlier,
            Overlap::Later,
            Overlap::Skip,
            Overlap::Error,
        ][usize::from(b / 5 % 5)],
        sub_daily: SubDaily::LocalLabels,
    });
    let query = Query {
        cursor: at(cursor),
        length: 1 + i64::from(bytes.next()) * 338,
        items: 1 + usize::from(flags >> 4) % 6,
    };

    let mut spec = Spec::new();
    let mut start = None;
    let mut end = None;
    if flags & 1 != 0 {
        start = Some(bytes.near(cursor));
        spec = spec.starting(start.unwrap());
    }
    if flags & 2 != 0 {
        end = Some(bytes.near(cursor));
        spec = spec.ending(end.unwrap());
    }
    let mut calendars = Vec::new();
    for _ in 0..counts % 4 {
        let Some(c) = bytes.calendar() else {
            return;
        };
        calendars.push(c.clone());
        spec = spec.calendar(c).unwrap();
    }
    let mut intervals = Vec::new();
    for _ in 0..counts / 4 % 3 {
        let Some(i) = bytes.interval() else {
            return;
        };
        intervals.push(i);
        spec = spec.interval(i).unwrap();
    }
    let mut exclusions = Vec::new();
    for _ in 0..counts / 12 % 3 {
        let Some(c) = bytes.calendar() else {
            return;
        };
        exclusions.push(c.clone());
        spec = spec.exclude(c).unwrap();
    }
    // The rest of the input is up to three cron strings, one to a line.
    let mut crons = Vec::new();
    let wanted = usize::from(counts / 36 % 4);
    if wanted > 0 {
        let Ok(text) = core::str::from_utf8(bytes.0) else {
            return;
        };
        for line in text.split('\n').take(wanted) {
            let Some(c) = check_string(line) else {
                return;
            };
            let named = spec.zone_name().map(str::to_owned);
            spec = match spec.clone().cron_string(c.clone()) {
                Ok(spec) => spec,
                Err(e) => {
                    assert!(matches!(e, Error::Invalid(_)));
                    assert_ne!(named.as_deref(), c.zone_name());
                    return;
                }
            };
            crons.push(c);
        }
    }
    assert_eq!(spec.cron_strings(), crons);
    assert_eq!(spec.calendars(), calendars);
    assert_eq!(spec.intervals(), intervals);
    assert_eq!(spec.exclusions(), exclusions);
    assert_eq!(spec.start(), start);
    assert_eq!(spec.end(), end);

    // A prefix names the zone of the spec, which must then be supplied.
    let name = spec.zone_name().unwrap_or("Fuzz/Zone").to_owned();
    if spec.zone_name().is_some() {
        assert_eq!(spec.compile().err(), Some(Error::MissingZone));
        let other = Zone::new("Fuzz/Other Zone", "1", 0, &[]).unwrap();
        assert!(matches!(
            spec.compile_in(other, None),
            Err(Error::Invalid(_))
        ));
        let utc = Zone::new(&name, "1", 0, &[]).unwrap();
        let plan = spec.compile_in(utc, None).unwrap();
        check(&spec, &plan, LITERAL_CLOCK, Some(|_| 0), &query);
    } else {
        let plan = spec.compile().unwrap();
        check(&spec, &plan, LITERAL_CLOCK, Some(|_| 0), &query);
    }
    if flags & 4 == 0 {
        return;
    }

    // One hour forward and, two days later, one hour back.
    let changes = [
        Transition {
            at: at(FORWARD),
            offset: 3600,
        },
        Transition {
            at: at(BACK),
            offset: 0,
        },
    ];
    let zone = Zone::new(&name, "1", 0, &changes).unwrap();
    let literal: fn(Instant) -> i64 = |t| {
        if (FORWARD..BACK).contains(&t.unix_seconds()) {
            3600
        } else {
            0
        }
    };
    let plan = spec.compile_in(zone.clone(), None).unwrap();
    check(&spec, &plan, LITERAL_CLOCK, Some(literal), &query);
    if let Some(policy) = explicit {
        let plan = spec.compile_in(zone, Some(policy)).unwrap();
        let offset = (policy == LITERAL_CLOCK).then_some(literal);
        check(&spec, &plan, policy, offset, &query);
    }
});
