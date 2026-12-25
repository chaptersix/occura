//! The overlap query: `overlapping` and `resume_overlapping`.
//!
//! The first byte picks the case. A rule, alone or in a set, is compared with
//! the independent model of lengths and overlap, faults included. A cron plan,
//! a Temporal plan and a set of them are compared with a test of each start by
//! `end_of`. Each property quotes its sentence of "Occurrences that overlap a
//! window" in docs/engine.md.
#![no_main]
#[allow(dead_code)]
#[path = "../../design/duration_reference.rs"]
mod model;

use libfuzzer_sys::fuzz_target;
use model::{Answer, Fault, Fold, Side, Source};
use occura::recurrence::cron::{Cron, CronPlan, Dialect};
use occura::recurrence::temporal::{Calendar, Field, Interval, Range as Span, Spec, SpecPlan};
use occura::recurrence::*;
use std::ops::Range;

/// More than any case here needs. A search that runs out of it is not compared.
const WORK: usize = 200_000;
/// For a set. Its unit is a member query, and a length of ten thousand years
/// over members that exclude each other spends any budget.
const SET_WORK: usize = 1_000;
const DAY: i64 = 86_400;
const FIRST: i64 = model::FIRST;
const LAST: i64 = model::LAST;
/// The most pages that one input walks, and of those the ones that the model
/// is asked for again. Each of its answers walks a rule from its start.
const PAGES: usize = 24;
const MODEL_PAGES: usize = 6;
/// The most starts of a set that the model is asked about.
const SET_STARTS: usize = 100;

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
    fn below(&mut self, n: u8) -> u8 {
        self.next() % n
    }
    fn word(&mut self) -> u16 {
        u16::from_le_bytes([self.next(), self.next()])
    }
    fn signed(&mut self) -> i64 {
        i64::from(self.word() as i16)
    }
    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[usize::from(self.next()) % from.len()]
    }
}

fn at(unix: i64) -> Instant {
    Instant::from_unix(unix.clamp(FIRST, LAST)).unwrap()
}

fn unix(text: &str) -> i64 {
    text.parse::<Instant>().unwrap().unix_seconds()
}

/// The label of a count of seconds, without a `Z`.
fn label(seconds: i64) -> String {
    let text = at(seconds).to_string();
    text.trim_end_matches('Z').to_string()
}

// ---------------------------------------------------------------- zones

/// One table for both sides.
struct Table {
    initial: i64,
    changes: Vec<(i64, i64)>,
}

impl Table {
    /// UTC, New York, a half-hour change, a day that is skipped, a day that is
    /// repeated and a fixed +14:00. The changes are near 10 March 2024.
    fn new(choice: u8) -> Table {
        let change = unix("20240310T070000Z");
        let back = unix("20241103T060000Z");
        let (initial, changes) = match choice % 6 {
            0 => (0, vec![]),
            1 => (
                -18_000,
                vec![
                    (change, -14_400),
                    (change + 3 * DAY, -18_000),
                    (back, -14_400),
                ],
            ),
            2 => (37_800, vec![(change, 39_600), (change + 4 * DAY, 37_800)]),
            3 => (-36_000, vec![(change, 50_400)]),
            4 => (50_400, vec![(change, -36_000)]),
            _ => (50_400, vec![]),
        };
        Table { initial, changes }
    }
    /// V of the profile.
    fn spread(&self) -> i64 {
        let offsets = || self.changes.iter().map(|c| c.1).chain([self.initial]);
        offsets().max().unwrap() - offsets().min().unwrap()
    }
    fn model(&self, name: &str) -> model::Zone {
        model::Zone::table(name, self.initial, &self.changes)
    }
    fn engine(&self, name: &str) -> Zone {
        let changes: Vec<_> = self
            .changes
            .iter()
            .map(|&(t, offset)| Transition {
                at: at(t),
                offset: offset as i32,
            })
            .collect();
        Zone::new(name, "fuzz", self.initial as i32, &changes).unwrap()
    }
}

// ---------------------------------------------------------------- windows

#[derive(Clone, Debug)]
struct Ask {
    window: Range<(i64, u32)>,
    after: Option<i64>,
    items: usize,
}

impl Ask {
    /// A window of up to about four days around `near`, sometimes reversed or
    /// empty, with a cursor that need not be a start.
    fn read(bytes: &mut Bytes, near: i64) -> Ask {
        let nanos = [0, 0, 0, 1, 500_000_000, 999_999_999];
        let start = (near + 7 * bytes.signed()).clamp(FIRST, LAST);
        let width = match bytes.below(8) {
            0 => 0,
            1 => 1,
            2 => 60,
            3 => 3_600,
            4 => 90_000,
            5 => -1,
            _ => i64::from(bytes.word()) * 5,
        };
        let end = (start + width).clamp(FIRST, LAST);
        let window = (start, bytes.pick(&nanos))..(end, bytes.pick(&nanos));
        let after = match bytes.below(4) {
            0 => Some((start + bytes.signed()).clamp(FIRST, LAST)),
            1 => Some((end - i64::from(bytes.next())).clamp(FIRST, LAST)),
            _ => None,
        };
        let items = match bytes.below(16) {
            0 => 0,
            1 => 65_536,
            2 => 65_537,
            n => 1 + usize::from(n % 5),
        };
        Ask {
            window,
            after,
            items,
        }
    }
    /// Half the time, move the window to begin within a second of the end of
    /// an occurrence, which is where the search bound and the test of an end
    /// are exact, and sometimes the cursor to within a second of its start.
    fn snap(&mut self, bytes: &mut Bytes, listed: &[(i64, i64)]) {
        let choice = bytes.next();
        let pick = usize::from(bytes.next());
        if choice % 2 == 1 || listed.is_empty() {
            return;
        }
        let (s, e) = listed[pick % listed.len()];
        let beside = |t: i64, c: u8| (t + i64::from(c % 3) - 1).clamp(FIRST, LAST);
        let width = self.window.end.0 - self.window.start.0;
        self.window.start.0 = beside(e, choice / 2);
        self.window.end.0 = (self.window.start.0 + width).clamp(FIRST, LAST);
        if (choice / 8).is_multiple_of(4) {
            self.after = Some(beside(s, choice / 32));
        }
    }
    fn times(&self) -> Range<QueryTime> {
        let time = |(s, n)| QueryTime::from_unix(s, n).unwrap();
        time(self.window.start)..time(self.window.end)
    }
    fn model(&self) -> model::Window {
        let bound = |(s, n)| model::Bounded::at(s, n);
        model::Window {
            from: bound(self.window.start),
            to: bound(self.window.end),
        }
    }
    /// ceil(a), floor(a) and ceil(b).
    fn rounded(&self) -> (i64, i64, i64) {
        let ceil = |(s, n): (i64, u32)| s + i64::from(n > 0);
        (
            ceil(self.window.start),
            self.window.start.0,
            ceil(self.window.end),
        )
    }
    /// "The test for whole seconds s and e is s < ceil(b) and (e > floor(a) or
    /// s >= ceil(a)), after checking a < b on the original values." "An empty
    /// window, a = b, intersects nothing."
    fn meets(&self, s: i64, e: i64) -> bool {
        let (up, down, stop) = self.rounded();
        self.window.start < self.window.end && s < stop && (e > down || s >= up)
    }
    fn with(&self, after: Option<i64>, items: usize) -> Ask {
        Ask {
            window: self.window.clone(),
            after,
            items,
        }
    }
}

// ---------------------------------------------------------------- the query

trait Query {
    fn ask(&self, ask: &Ask, work: usize) -> Result<Spans, Error>;
    /// The budget of a query that is compared.
    fn budget(&self) -> usize;
}

macro_rules! query {
    ($($plan:ty: $budget:expr),*) => {$(
        impl Query for $plan {
            fn budget(&self) -> usize {
                $budget
            }
            fn ask(&self, ask: &Ask, work: usize) -> Result<Spans, Error> {
                let limits = Limits { items: ask.items, work };
                match ask.after {
                    None => self.overlapping(ask.times(), limits),
                    Some(t) => self.resume_overlapping(ask.times(), (at(t), at(t)), limits),
                }
            }
        }
    )*};
}
query!(Plan: WORK, CronPlan: WORK, SpecPlan: WORK, RecurrenceSet: SET_WORK);

/// Start and end of each item, and the cursor.
type Page = (Vec<(i64, i64)>, Option<i64>);

/// "A page holds items of key, start and end in ascending order of (start,
/// key). For a plan and a `RecurrenceSet` the key equals the start". Also every
/// item overlaps the window and lies after the cursor.
fn read(ask: &Ask, page: Spans) -> Page {
    let mut items: Vec<(i64, i64)> = Vec::new();
    for item in page.items() {
        let (s, e) = (item.start().unix_seconds(), item.end().unix_seconds());
        assert_eq!(item.key(), item.start(), "{ask:?}");
        assert!(e >= s && ask.meets(s, e), "({s}, {e}) {ask:?}");
        assert!(ask.after.is_none_or(|t| s > t), "({s}, {e}) {ask:?}");
        assert!(items.last().is_none_or(|last| last.0 < s), "{ask:?}");
        items.push((s, e));
    }
    assert!(items.len() <= ask.items, "{ask:?}");
    // "`Page.more` is the pair (start, key) of the last item when a further item
    // intersects the window."
    let more = page.more().map(|(start, key)| {
        assert_eq!(start, key, "{ask:?}");
        assert_eq!(items.len(), ask.items, "{ask:?}");
        assert_eq!(items.last().unwrap().0, start.unix_seconds(), "{ask:?}");
        start.unix_seconds()
    });
    (items, more)
}

fn answer(plan: &dyn Query, ask: &Ask, work: usize) -> Result<Page, Error> {
    plan.ask(ask, work).map(|page| read(ask, page))
}

/// "The cursor is checked first, then the window and a page of zero, then the
/// item bound. An empty window then returns an empty page and costs nothing."
/// "A cursor whose start is at or after b is `Invalid(Reason::Cursor)`." True
/// if the arguments settle the answer.
fn arguments(plan: &dyn Query, ask: &Ask) -> bool {
    let stop = ask.rounded().2;
    let want = if ask.after.is_some_and(|t| t >= stop) {
        Err(Error::Invalid(Reason::Cursor))
    } else if ask.window.start > ask.window.end || ask.items == 0 {
        Err(Error::Invalid(Reason::RangeOrPageSize))
    } else if ask.items > 65_536 {
        Err(Error::InputLimit)
    } else if ask.window.start == ask.window.end {
        Ok((vec![], None))
    } else {
        return false;
    };
    assert_eq!(answer(plan, ask, 0), want, "{ask:?}");
    true
}

/// "If `work` runs out the call returns BudgetExceeded without a partial
/// answer." And of "What work promises": "An outcome other than BudgetExceeded
/// under one budget is the outcome under every larger one." Returns the least
/// budget that does not run out.
fn work(plan: &dyn Query, ask: &Ask, full: &Result<Page, Error>, some: usize) -> usize {
    let short = Err(Error::BudgetExceeded);
    let (mut low, mut high) = (0, plan.budget());
    while low < high {
        let middle = (low + high) / 2;
        if answer(plan, ask, middle) == short {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    for w in [low, low + 1, some] {
        let got = answer(plan, ask, w);
        let want = if w < low { &short } else { full };
        assert_eq!(&got, want, "work {w} of {low}, {ask:?}");
    }
    low
}

/// "The next page continues strictly after it, so pages joined together equal
/// one larger page, even when many occurrences are in progress at a and their
/// starts lie before the window."
fn joined(plan: &dyn Query, ask: &Ask) {
    let whole = answer(plan, &ask.with(ask.after, 512), plan.budget());
    let Ok((whole, None)) = whole else { return };
    let mut after = ask.after;
    let mut seen = 0;
    for _ in 0..PAGES {
        let (items, more) = match answer(plan, &ask.with(after, ask.items), plan.budget()) {
            Ok(page) => page,
            // A later page is a search of its own, with its own budget.
            Err(Error::BudgetExceeded) => return,
            Err(e) => panic!("a page fails with {e:?} where one call succeeds, {ask:?}"),
        };
        assert!(whole[seen..].starts_with(&items), "{ask:?}");
        seen += items.len();
        let Some(last) = more else {
            assert_eq!(seen, whole.len(), "{ask:?}");
            return;
        };
        after = Some(last);
    }
}

// ---------------------------------------------------------------- rules and the model

fn fault(error: &Error) -> Fault {
    match error {
        Error::Invalid(Reason::Cursor) => Fault::Cursor,
        Error::Invalid(Reason::RangeOrPageSize) => Fault::RangeOrPageSize,
        Error::Invalid(_) => Fault::Invalid,
        Error::Unsynchronized => Fault::Unsynchronized,
        Error::MissingTime => Fault::MissingTime,
        Error::RepeatedTime => Fault::RepeatedTime,
        Error::OutOfRange => Fault::OutOfRange,
        Error::InputLimit => Fault::InputLimit,
        other => panic!("no fault of the model is {other:?}"),
    }
}

fn policy(bytes: &mut Bytes) -> (Policy, model::Policy) {
    let (gap, model_gap) = bytes.pick(&[
        (Gap::ShiftForward, model::Gap::Forward),
        (Gap::ShiftForward, model::Gap::Forward),
        (Gap::Skip, model::Gap::Skip),
        (Gap::ShiftBackward, model::Gap::Backward),
        (Gap::Transition, model::Gap::Boundary),
        (Gap::Error, model::Gap::Reject),
    ]);
    let (overlap, fold) = bytes.pick(&[
        (Overlap::Earlier, Fold::Earlier),
        (Overlap::Earlier, Fold::Earlier),
        (Overlap::Later, Fold::Later),
        (Overlap::Both, Fold::Both),
        (Overlap::Skip, Fold::Skip),
        (Overlap::Error, Fold::Reject),
    ]);
    let ours = Policy {
        gap,
        overlap,
        ..PRE_TRANSITION
    };
    (
        ours,
        model::Policy {
            gap: model_gap,
            fold,
        },
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Basis {
    Utc,
    Zoned,
    Floating,
    Date,
}

/// A DURATION value, also one that is past the limit of a length.
fn duration(bytes: &mut Bytes, dates: bool) -> String {
    let days = bytes.pick(&[1, 1, 2, 7, 30, 3_652_058, 3_652_059]);
    let seconds = 1 + u32::from(bytes.word());
    match bytes.below(if dates { 2 } else { 5 }) {
        0 => format!("P{days}D"),
        1 => "P1W".to_string(),
        2 => format!("PT{seconds}S"),
        3 => format!("PT{}H{}M", seconds % 60, seconds % 59 + 1),
        _ => format!("P{days}DT{seconds}S"),
    }
}

/// Near a change of the zone, the first days of year 1 or the last of year 9999.
/// The members of a set share it, as the model walks each rule from its start.
fn anchor(bytes: &mut Bytes) -> i64 {
    bytes.pick(&[
        unix("20240308T000000Z"),
        unix("20240308T000000Z"),
        unix("20240309T000000Z"),
        unix("20240310T000000Z"),
        unix("20240312T000000Z"),
        unix("00010101T000000Z"),
        unix("99991227T000000Z"),
    ])
}

/// A fragment within three days of `anchor`, and the label of its start.
fn fragment(bytes: &mut Bytes, anchor: i64) -> (String, Basis, i64) {
    let basis = bytes.pick(&[
        Basis::Zoned,
        Basis::Zoned,
        Basis::Utc,
        Basis::Floating,
        Basis::Date,
    ]);
    let minute = bytes.pick(&[0, 30, 15, 59]);
    let mut start =
        anchor + DAY * i64::from(bytes.below(3)) + 3_600 * i64::from(bytes.below(24)) + 60 * minute;
    if basis == Basis::Date {
        start -= start.rem_euclid(DAY);
    }
    let zone = if basis == Basis::Zoned {
        ";TZID=Fuzz"
    } else {
        ""
    };
    let written = |t: i64| match basis {
        Basis::Utc => format!("{}Z", label(t)),
        Basis::Date => label(t)[..8].to_string(),
        _ => label(t),
    };
    let params = |name: &str| match basis {
        Basis::Date => format!("{name};VALUE=DATE:"),
        _ => format!("{name}{zone}:"),
    };
    let mut text = params("DTSTART") + &written(start);
    let step = match basis {
        Basis::Date => DAY,
        _ => 1_800,
    };
    let weekday =
        ["TH", "FR", "SA", "SU", "MO", "TU", "WE"][(start.div_euclid(DAY).rem_euclid(7)) as usize];
    let hour = start.rem_euclid(DAY) / 3_600;
    let interval = 1 + bytes.below(3);
    let kinds = if basis == Basis::Date { 4 } else { 8 };
    let rule = match bytes.below(kinds) {
        0 => None,
        1 => Some(format!("FREQ=DAILY;INTERVAL={interval}")),
        2 => Some(format!("FREQ=WEEKLY;BYDAY={weekday},MO")),
        3 => Some("FREQ=MONTHLY".to_string()),
        4 => Some(format!("FREQ=HOURLY;INTERVAL={}", 1 + bytes.below(26))),
        5 => Some(format!("FREQ=MINUTELY;INTERVAL={}", 11 + bytes.below(90))),
        6 => Some(format!(
            "FREQ=DAILY;BYHOUR={hour},{};BYMINUTE={minute},45",
            (hour + 1) % 24
        )),
        _ => Some("FREQ=HOURLY;BYMINUTE=0,15,30,59".to_string()),
    };
    if let Some(rule) = rule {
        text += "\nRRULE:";
        text += &rule;
        match bytes.below(4) {
            0 => text += &format!(";COUNT={}", 1 + bytes.below(40)),
            // A UTC UNTIL goes with a UTC or zoned start.
            1 => {
                let until = written(start + step * i64::from(bytes.next()));
                let z = if basis == Basis::Zoned { "Z" } else { "" };
                text += &format!(";UNTIL={until}{z}");
            }
            _ => {}
        }
    }
    match bytes.below(8) {
        0 => {}
        1 => {
            let end = start + step * (1 + i64::from(bytes.below(100)));
            text += &format!("\n{}{}", params("DTEND"), written(end));
        }
        _ => text += &format!("\nDURATION:{}", duration(bytes, basis == Basis::Date)),
    }
    for name in ["RDATE", "EXDATE"] {
        for _ in 0..bytes.below(4).saturating_sub(1) {
            let t = start + step * bytes.signed().rem_euclid(200);
            text += &format!("\n{}{}", params(name), written(t));
        }
    }
    (text, basis, start)
}

/// One plan of both sides. `None` if the model does not cover the fragment or
/// both refuse it.
fn member(bytes: &mut Bytes, table: &Table, anchor: i64) -> Option<(Plan, Source, i64, String)> {
    let (text, basis, start) = fragment(bytes, anchor);
    let (ours, theirs) = policy(bytes);
    let utc = basis == Basis::Utc;
    let name = if utc { "UTC" } else { "Fuzz" };
    let modelled = model::read(&text).and_then(|fragment| {
        let zone = if utc {
            model::Zone::utc()
        } else {
            table.model(name)
        };
        fragment.compile(&zone, theirs)
    });
    if modelled.as_ref().err() == Some(&Fault::NotModelled) {
        return None;
    }
    let compiled = Schedule::parse(&text).and_then(|schedule| match utc {
        true => schedule.compile(),
        false => schedule.compile_in(table.engine(name), ours),
    });
    let case = format!("{text}\n{ours:?} zone {:?}", table.changes);
    match (compiled, modelled) {
        (Ok(plan), Ok(source)) => {
            // A length can also be attached to a plan that has none written.
            let attached = bytes.below(4) == 0;
            if !attached {
                return Some((plan, source.into(), start, case));
            }
            let days = i64::from(bytes.below(3));
            let seconds = match basis {
                Basis::Date => 0,
                _ => i64::from(bytes.word()),
            };
            let longer = plan
                .clone()
                .lasting(Length::nominal(days as u64, seconds as u64));
            let modelled = Source::from(source).attach(model::Length::new(days, seconds));
            match (longer, modelled) {
                (Ok(plan), Ok(source)) => {
                    let case = format!("{case} lasting {days} d {seconds} s");
                    Some((plan, source, start, case))
                }
                (longer, modelled) => {
                    assert_eq!(
                        longer.map(|_| ()).map_err(|e| fault(&e)),
                        modelled.map(|_| ()),
                        "attaching to {case}"
                    );
                    None
                }
            }
        }
        (compiled, modelled) => {
            assert_eq!(
                compiled.map(|_| ()).map_err(|e| fault(&e)),
                modelled.map(|_| ()),
                "compiling {case}"
            );
            None
        }
    }
}

fn label_fault(answer: &Answer) -> bool {
    match answer {
        Answer::Fails(fault) => matches!(fault, Fault::MissingTime | Fault::RepeatedTime),
        Answer::FailsWithOneOf(_) | Answer::Open(_) => true,
        Answer::Page(_) => false,
    }
}

fn of_side(source: &Source, side: Side) -> impl Iterator<Item = &Source> {
    let Source::Set(members) = source else {
        panic!("a plan has no members")
    };
    members.iter().filter(move |m| m.0 == side).map(|m| &m.1)
}

/// The occurrences of `source` that a page of this query can hold.
fn hits(source: &Source, ask: &Ask) -> Vec<(i64, i64)> {
    let hits = source.occurrences(ask.rounded().2).into_iter();
    hits.filter(|&(s, e)| ask.after.is_none_or(|t| s > t) && ask.meets(s, e))
        .collect()
}

/// The one open class, "set member order, unspecified", of a page of a set of
/// plans, as design/duration_evaluator.rs defines it with `outcomes`,
/// `excluded_members` and `included_members_fail`: at a start that the merge
/// tests an excluded member fails and another one has the start, at no tested
/// start one fails and none has it, and no included member fails.
fn member_order(source: &Source, ask: &Ask) -> bool {
    let (window, after) = (ask.model(), ask.after);
    let stops = hits(source, ask).into_iter().enumerate();
    let mut stops = stops.filter(|&(place, hit)| place == ask.items || hit.1 > LAST);
    let stop = stops.next().map_or(ask.rounded().2, |(_, hit)| hit.0);

    let tested: std::collections::BTreeSet<i64> = of_side(source, Side::Include)
        .flat_map(|member| hits(member, ask))
        .map(|hit| hit.0)
        .filter(|&s| s <= stop)
        .collect();
    let mut open = false;
    for s in tested {
        let (mut has, mut fails) = (false, false);
        for member in of_side(source, Side::Exclude) {
            match member.end_of(s) {
                Ok(end) => has |= end.is_some(),
                Err(Answer::Fails(Fault::OutOfRange)) => has = true,
                Err(Answer::Fails(_)) => fails = true,
                Err(other) => panic!("a plan leaves nothing open: {other:?}"),
            }
        }
        if fails && !has {
            return false;
        }
        open |= fails;
    }

    // Each included member as a plan, up to its own first occurrence at or
    // after where the set stops. After one in the last second nothing is left
    // to ask it.
    let stop = stop.min(ask.rounded().2 - 1);
    open && of_side(source, Side::Include).all(|member| {
        let own = hits(member, ask);
        if own.iter().any(|hit| hit.1 > LAST) {
            return false;
        }
        let before = own.iter().filter(|hit| hit.0 < stop).count();
        let answer = match before {
            _ if before == own.len() => member.query(window, after, 65_536),
            0 => {
                let to = model::Bounded::at(own[0].0, 0);
                if window.from >= to {
                    return false;
                }
                member.query(model::Window { to, ..window }, after, 65_536)
            }
            before => member.query(window, after, before),
        };
        !label_fault(&answer)
    })
}

/// The engine and the model give the same page or the same fault. Returns the
/// engine's answer, or `None` in the open class of the order of members or if
/// the budget ran out, which the model does not count.
fn compare(
    plan: &dyn Query,
    source: &Source,
    ask: &Ask,
    case: &str,
) -> Option<Result<Page, Error>> {
    let got = answer(plan, ask, plan.budget());
    if got == Err(Error::BudgetExceeded) {
        return None;
    }
    let after = ask.after;
    let want = source.query(ask.model(), after, ask.items);
    if matches!(source, Source::Set(_)) && label_fault(&want) && member_order(source, ask) {
        // Any order gives a fault of a label or the page.
        match &got {
            Err(Error::MissingTime | Error::RepeatedTime) => {}
            Ok((items, more)) => {
                let page = model::Page {
                    items: items.clone(),
                    more: *more,
                };
                let filtered = source.filtered(ask.model(), after, ask.items);
                assert_eq!(Answer::Page(page), filtered, "{ask:?}\n{case}");
            }
            Err(other) => panic!("{other:?} for {want:?}, {ask:?}\n{case}"),
        }
        return None;
    }
    match want {
        Answer::Page(want) => assert_eq!(got, Ok((want.items, want.more)), "{ask:?}\n{case}"),
        Answer::Fails(want) => assert_eq!(
            got.as_ref().map_err(fault).err(),
            Some(want),
            "{got:?} {ask:?}\n{case}"
        ),
        Answer::FailsWithOneOf(any) => assert!(
            got.as_ref().is_err_and(|e| any.contains(&fault(e))),
            "{got:?}, not one of {any:?}, {ask:?}\n{case}"
        ),
        Answer::Open(why) => panic!("the model leaves a set of plans open: {why}\n{case}"),
    }
    Some(got)
}

/// The pages of the engine, one by one, against those of the model, faults
/// included.
fn pages(plan: &dyn Query, source: &Source, ask: &Ask, most: usize, case: &str) {
    let mut ask = ask.clone();
    for _ in 0..most {
        let Some(Ok((_, Some(last)))) = compare(plan, source, &ask, case) else {
            return;
        };
        ask.after = Some(last);
    }
}

/// "A second, smaller query gives the end of one occurrence from its start. An
/// instant that is not a start has no end. Under an error policy it fails
/// exactly when `matches` at that instant fails."
fn ends(plan: &Plan, source: &Source, t: i64, case: &str) {
    let t = at(t);
    let matches = plan.matches(t, WORK);
    let end = plan.end_of(t, WORK);
    if matches == Err(Error::BudgetExceeded) || end == Err(Error::BudgetExceeded) {
        return;
    }
    match &matches {
        Ok(false) => assert_eq!(end, Ok(None), "{t}\n{case}"),
        Ok(true) => assert!(
            matches!(end, Ok(Some(e)) if e >= t) || end == Err(Error::OutOfRange),
            "{end:?} at {t}\n{case}"
        ),
        Err(e) => assert_eq!(end.as_ref().err(), Some(e), "{t}\n{case}"),
    }
    let got = end.map(|end| end.map(|e| e.unix_seconds()));
    match source.end_of(t.unix_seconds()) {
        Ok(want) => assert_eq!(got, Ok(want), "end of {t}\n{case}"),
        Err(Answer::Fails(want)) => {
            assert_eq!(got.map_err(|e| fault(&e)), Err(want), "end of {t}\n{case}");
        }
        Err(other) => panic!("a plan leaves nothing open: {other:?}\n{case}"),
    }
}

/// "A call that returns n items therefore costs at most what a query for
/// starts, from where step 1 begins, costs to reach its (n + 1 + r)th start or
/// b, plus n + 1 + r. Here r is the number of starts tested and rejected."
fn bound(plan: &Plan, source: &Source, ask: &Ask, least: usize, items: usize, case: &str) {
    let Source::Plan(model) = source else { return };
    let (_, Some(search)) = model.query(ask.model(), ask.after, ask.items) else {
        return;
    };
    let window = QueryTime::from(at(search.lower))..ask.times().end;
    if window.start >= window.end {
        return;
    }
    let reached = (items + search.rejected).max(1);
    if reached > 65_536 {
        return;
    }
    let starts = |work| {
        plan.between(
            window.clone(),
            Limits {
                items: reached,
                work,
            },
        )
    };
    if starts(WORK).is_err() {
        return;
    }
    let (mut low, mut high) = (0, WORK);
    while low < high {
        let middle = (low + high) / 2;
        match starts(middle) {
            Err(Error::BudgetExceeded) => low = middle + 1,
            _ => high = middle,
        }
    }
    let most = low + items + 1 + search.rejected;
    assert!(
        least <= most,
        "{least} units for {items} items, r = {}, starts cost {low}, {ask:?}\n{case}",
        search.rejected
    );
}

/// A rule, alone or in a set of up to three members.
fn rules(bytes: &mut Bytes, set: bool) {
    let table = Table::new(bytes.next());
    let anchor = anchor(bytes);
    let Some((plan, source, start, mut case)) = member(bytes, &table, anchor) else {
        return;
    };
    let near = start - table.initial;
    let mut ask = Ask::read(bytes, near);
    // The model walks a rule from its start to the window, so a window must not
    // move to the end of a length of many years.
    let listed: Vec<_> = source
        .occurrences(near + 10 * DAY)
        .into_iter()
        .filter(|&(_, e)| e < near + 50 * DAY)
        .collect();
    ask.snap(bytes, &listed);
    let some = usize::from(bytes.word());
    let mut members = None;
    let (query, source): (&dyn Query, Source) = if set {
        let mut set = RecurrenceSet::new().include(plan);
        let mut sources = vec![(Side::Include, source)];
        for _ in 0..1 + bytes.below(2) {
            let Some((plan, source, _, more)) = member(bytes, &table, anchor) else {
                continue;
            };
            let exclude = bytes.below(2) == 0;
            case += &format!("\n{} {more}", if exclude { "exclude" } else { "include" });
            if exclude {
                set = set.exclude(plan);
                sources.push((Side::Exclude, source));
            } else {
                set = set.include(plan);
                sources.push((Side::Include, source));
            }
        }
        (members.insert(set), Source::Set(sources))
    } else {
        if arguments(&plan, &ask) {
            return;
        }
        for t in [ask.window.start.0, ask.window.end.0, near, start] {
            ends(&plan, &source, t, &case);
        }
        if let Some(Ok((items, _))) = compare(&plan, &source, &ask, &case) {
            for &(s, _) in items.iter().take(3) {
                ends(&plan, &source, s, &case);
                ends(&plan, &source, s + 1, &case);
            }
        }
        let full = answer(&plan, &ask, WORK);
        if full != Err(Error::BudgetExceeded) {
            let least = work(&plan, &ask, &full, some);
            if let Ok((items, _)) = &full {
                bound(&plan, &source, &ask, least, items.len(), &case);
            }
        }
        pages(&plan, &source, &ask, MODEL_PAGES, &case);
        return joined(&plan, &ask);
    };
    if arguments(query, &ask) {
        return;
    }
    let full = answer(query, &ask, query.budget());
    if full != Err(Error::BudgetExceeded) {
        work(query, &ask, &full, some);
    }
    joined(query, &ask);
    // The model asks an excluded member about each start that the merge tests,
    // and each question walks the member from its start.
    if source.occurrences(ask.rounded().2).len() <= SET_STARTS {
        pages(query, &source, &ask, MODEL_PAGES, &case);
    }
}

// ---------------------------------------------------------------- cron, Temporal and sets

/// A member of a caller's own type, without `spans`.
struct Own(CronPlan);

impl Occurrences for Own {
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

/// A length to attach: none, up to ten days, or one that reaches across the
/// years.
fn length(bytes: &mut Bytes) -> Option<(u64, u64)> {
    let days = bytes.pick(&[0, 0, 1, 2, 7, 10]);
    let seconds = bytes.pick(&[0, 1, 1_799, 3_600, 90_000]) + u64::from(bytes.next());
    match bytes.below(16) {
        0 => None,
        1 => Some((0, 315_537_897_599 - seconds)),
        2 => Some((3_652_000, seconds)),
        _ => Some((days, seconds)),
    }
}

/// Every start in the range with its end, `None` past the last year.
type Listed = Option<Vec<(i64, Option<i64>)>>;

macro_rules! listed {
    ($name:ident, $plan:ty) => {
        fn $name(plan: &$plan, range: Range<i64>) -> Listed {
            let limits = Limits {
                items: 65_536,
                work: WORK,
            };
            let page = plan.between(at(range.start)..at(range.end), limits).ok()?;
            if page.more.is_some() {
                return None;
            }
            let end = |t: Instant| match plan.end_of(t, WORK) {
                Ok(Some(end)) => Some((t.unix_seconds(), Some(end.unix_seconds()))),
                Err(Error::OutOfRange) => Some((t.unix_seconds(), None)),
                Err(Error::BudgetExceeded) => None,
                other => panic!("{t} is a start and has {other:?}"),
            };
            page.items.into_iter().map(end).collect()
        }
    };
}
listed!(cron_listed, CronPlan);
listed!(spec_listed, SpecPlan);

/// A plan of one of the two formats, what it lists and N of its length.
enum Other {
    Cron(CronPlan, u64),
    Spec(SpecPlan, u64),
}

impl Other {
    fn read(bytes: &mut Bytes, table: &Table, ours: Policy) -> Option<(Other, String)> {
        let zone = table.engine("Fuzz");
        let length = length(bytes);
        let n = length.map_or(0, |(d, t)| 86_400 * d + t);
        if bytes.below(2) == 0 {
            let minute = bytes.pick(&["0", "30", "*/13", "*/29", "5,45", "59"]);
            let hour = bytes.pick(&["*", "1", "2", "1-3", "*/5", "7,19"]);
            let day = bytes.pick(&["*", "*", "9-12", "10", "1", "31"]);
            let weekday = bytes.pick(&["*", "*", "0", "1-5"]);
            let text = format!("{minute} {hour} {day} * {weekday}");
            let cron = Cron::parse(Dialect::Vixie, &text).unwrap();
            let mut plan = cron.compile_in(zone, Some(ours)).ok()?;
            if let Some((d, t)) = length {
                plan = plan.lasting(Length::nominal(d, t)).ok()?;
            }
            let case = format!("cron {text} lasting {length:?}");
            return Some((Other::Cron(plan, n), case));
        }
        let every = 600 + 61 * u64::from(bytes.word() % 2_000);
        let phase = u64::from(bytes.word()) % every;
        let hour = i32::from(bytes.below(24));
        let minute = bytes.pick(&[0, 15, 30, 59]);
        let calendar = Calendar::daily()
            .with(Field::Hour, &[Span::value(hour)])
            .and_then(|c| c.with(Field::Minute, &[Span::value(minute)]))
            .unwrap();
        let spec = Spec::new()
            .calendar(calendar)
            .and_then(|spec| spec.interval(Interval::new(every, phase).unwrap()))
            .unwrap();
        let mut plan = spec.compile_in(zone, Some(ours)).ok()?;
        if let Some((d, t)) = length {
            plan = plan.lasting(Length::nominal(d, t)).ok()?;
        }
        let case = format!("spec {hour}:{minute} every {every} phase {phase} lasting {length:?}");
        Some((Other::Spec(plan, n), case))
    }
    fn n(&self) -> u64 {
        match self {
            Other::Cron(_, n) | Other::Spec(_, n) => *n,
        }
    }
    fn listed(&self, range: Range<i64>) -> Listed {
        match self {
            Other::Cron(plan, _) => cron_listed(plan, range),
            Other::Spec(plan, _) => spec_listed(plan, range),
        }
    }
    fn query(&self) -> &dyn Query {
        match self {
            Other::Cron(plan, _) => plan,
            Other::Spec(plan, _) => plan,
        }
    }
    fn include(&self, set: RecurrenceSet) -> RecurrenceSet {
        match self {
            Other::Cron(plan, _) => set.include(plan.clone()),
            Other::Spec(plan, _) => set.include(plan.clone()),
        }
    }
    fn exclude(&self, set: RecurrenceSet) -> RecurrenceSet {
        match self {
            Other::Cron(plan, _) => set.exclude(plan.clone()),
            Other::Spec(plan, _) => set.exclude(plan.clone()),
        }
    }
}

/// The answer from a list of every occurrence that could overlap. "An item whose
/// end is outside the supported years fails the page with `OutOfRange`. The
/// lookahead that sets `Page.more` needs no reportable end".
fn tested(ask: &Ask, listed: &[(i64, Option<i64>)]) -> Result<Page, Error> {
    let mut hits: Vec<_> = listed
        .iter()
        .copied()
        // An end past the last year is after every window.
        .filter(|&(s, e)| ask.meets(s, e.unwrap_or(i64::MAX)) && ask.after.is_none_or(|t| s > t))
        .collect();
    let further = hits.len() > ask.items;
    hits.truncate(ask.items);
    let items: Option<Vec<_>> = hits.into_iter().map(|(s, e)| Some((s, e?))).collect();
    let items = items.ok_or(Error::OutOfRange)?;
    let more = items.last().map(|item| item.0).filter(|_| further);
    Ok((items, more))
}

/// Where the list of a slow test begins: well before any start that the profile
/// lets overlap, so that a bound that is too high is seen. `None` for a length
/// that is too long to list.
fn before(ask: &Ask, n: u64) -> Option<i64> {
    let n = i64::try_from(n).ok().filter(|&n| n <= 11 * DAY)?;
    Some(ask.window.start.0 - n - 3 * DAY)
}

fn others(bytes: &mut Bytes) {
    let table = Table::new(bytes.next());
    // The error policies are left to the rules, whose faults the model gives.
    let gap = bytes.pick(&[Gap::ShiftForward, Gap::Skip, Gap::Transition]);
    let overlap = bytes.pick(&[Overlap::Earlier, Overlap::Both, Overlap::Later]);
    let ours = Policy {
        gap,
        overlap,
        ..PRE_TRANSITION
    };
    let anchor = bytes.pick(&[
        unix("20240310T070000Z"),
        unix("20240310T070000Z"),
        unix("20240312T000000Z"),
        unix("99991231T000000Z"),
        unix("00010102T000000Z"),
        unix("19700102T000000Z"),
    ]);
    let mut ask = Ask::read(bytes, anchor);
    let some = usize::from(bytes.word());
    let Some((one, case)) = Other::read(bytes, &table, ours) else {
        return;
    };
    // The starts of the two days before a time near the anchor, less the length.
    let near = ask.window.start.0;
    let n = i64::try_from(one.n()).ok().filter(|&n| n <= 11 * DAY);
    let listed = n.and_then(|n| one.listed(near - n - 2 * DAY..near - n + DAY));
    let listed: Vec<_> = listed
        .into_iter()
        .flatten()
        .filter_map(|(s, e)| Some((s, e?)))
        .collect();
    ask.snap(bytes, &listed);
    let shape = bytes.below(4);
    if shape == 0 {
        // One plan. A length of years collects every item of a page from year
        // 1, and the budget is searched for by asking again and again, so such
        // a page is small.
        if before(&ask, one.n()).is_none() && ask.items == 65_536 {
            ask.items = 5;
        }
        let plan = one.query();
        if arguments(plan, &ask) {
            return;
        }
        let full = answer(plan, &ask, WORK);
        if full == Err(Error::BudgetExceeded) {
            return;
        }
        work(plan, &ask, &full, some);
        joined(plan, &ask);
        let n = one.n();
        let Some(from) = before(&ask, n) else { return };
        let Some(listed) = one.listed(from..ask.rounded().2) else {
            return;
        };
        assert_eq!(full, tested(&ask, &listed), "{ask:?}\n{case}");
        // "All of them lie within 2V of the lower bound, so r does not grow
        // with the length, and r = 0 when V = 0."
        let (up, down, _) = ask.rounded();
        let v = match n >= 86_400 {
            true => table.spread(),
            false => 0,
        };
        // V counts only for a length with days, so a shorter one has V = 0.
        let v = if matches!(&one, Other::Cron(..) | Other::Spec(..)) {
            v
        } else {
            0
        };
        let least = up.min(down - n as i64 - v + 1);
        for &(s, e) in &listed {
            let rejected =
                s >= least && s < ask.rounded().2 && !ask.meets(s, e.unwrap_or(i64::MAX));
            assert!(!rejected || s < least + 2 * v, "{s} {ask:?}\n{case}");
        }
        return;
    }
    // A set: the plan, a second one, and a third that is excluded or has no
    // `spans` of its own.
    let Some((two, second)) = Other::read(bytes, &table, ours) else {
        return;
    };
    let mut set = two.include(one.include(RecurrenceSet::new()));
    let mut case = format!("{case}\ninclude {second}");
    let mut excluded = None;
    let mut own = None;
    if shape >= 2 {
        if let Some((three, third)) = Other::read(bytes, &table, ours) {
            if shape == 2 {
                set = three.exclude(set);
                case += &format!("\nexclude {third}");
                excluded = Some(three);
            } else if let Other::Cron(plan, _) = three {
                case += &format!("\ninclude without spans {third}");
                set = set.include(Own(plan.clone()));
                own = Some(plan);
            }
        }
    }
    if arguments(&set, &ask) {
        return;
    }
    let full = answer(&set, &ask, set.budget());
    if full == Err(Error::BudgetExceeded) {
        return;
    }
    work(&set, &ask, &full, some);
    joined(&set, &ask);
    // "A set searches each included member from that member's own lower bound,
    // merges by start, takes the latest end, and tests exclusions by start."
    let longest = one.n().max(two.n());
    let Some(from) = before(&ask, longest) else {
        return;
    };
    let range = from..ask.rounded().2;
    let (Some(first), Some(second)) = (one.listed(range.clone()), two.listed(range.clone())) else {
        return;
    };
    let mut merged = std::collections::BTreeMap::new();
    let mut add = |s: i64, e: Option<i64>| {
        let end = e.unwrap_or(i64::MAX);
        let latest = merged.entry(s).or_insert(end);
        *latest = end.max(*latest);
    };
    first.into_iter().chain(second).for_each(|(s, e)| add(s, e));
    // "A member of a set that does not override `Occurrences::spans` has only
    // occurrences of length zero."
    if let Some(plan) = own {
        let Some(listed) = cron_listed(&plan, range.clone()) else {
            return;
        };
        listed.into_iter().for_each(|(s, _)| add(s, Some(s)));
    }
    if let Some(three) = excluded {
        let Some(listed) = three.listed(range) else {
            return;
        };
        listed.into_iter().for_each(|(s, _)| {
            merged.remove(&s);
        });
    }
    let listed: Vec<_> = merged
        .into_iter()
        .map(|(s, e)| (s, (e != i64::MAX).then_some(e)))
        .collect();
    assert_eq!(full, tested(&ask, &listed), "{ask:?}\n{case}");
}

fuzz_target!(|data: &[u8]| {
    let mut bytes = Bytes(data);
    match bytes.below(4) {
        0 | 1 => rules(&mut bytes, false),
        2 => rules(&mut bytes, true),
        _ => others(&mut bytes),
    }
});
