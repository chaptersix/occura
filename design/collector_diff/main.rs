//! Runner of the collector comparison. `design/collector_diff.rs` copies it
//! into a crate that links both engines. See docs/testing.md.
//!
//! COLLECTOR_CASES and COLLECTOR_SEED choose the cases, COLLECTOR_THREADS the
//! threads. COLLECTOR_CASE runs one case of the seed and prints its schedule.
mod generate;

use generate::{civil, draw, BasisSpec, Draft, PolicySpec, Profile, Rng, ZoneSpec, DAY, END};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, panic,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    thread,
    time::Instant as Timer,
};

const CASES: u64 = 80_000;
const SEED: u64 = 0x0cc0_5eed;
const EPOCH: i64 = 719_162 * DAY;
/// A probe ends after this many periods, with equal traces required up to
/// there. The lists follow FREQ from SECONDLY. A year costs the most to scan.
/// One case in sixteen may go eight times as far.
const LONGEST_SCAN: [usize; 7] = [150, 150, 150, 150, 80, 30, 8];

#[derive(Clone, Debug, PartialEq)]
enum Fail {
    Budget,
    Missing,
    Repeated,
    Range,
    Unsynchronized,
    Other(String),
    /// The probe reached LONGEST_SCAN periods.
    Cut,
    Panic,
}
impl Fail {
    fn name(&self) -> &'static str {
        match self {
            Self::Budget => "BudgetExceeded",
            Self::Missing => "MissingTime",
            Self::Repeated => "RepeatedTime",
            Self::Range => "OutOfRange",
            Self::Unsynchronized => "Unsynchronized",
            Self::Other(_) => "another error",
            Self::Cut => "scan cut short",
            Self::Panic => "panic on both sides",
        }
    }
}

/// The items of a page, the hit of a point query, or a yes or no. `more` is
/// the cursor text, the resume instant or the variant of `Next`.
#[derive(Clone, Debug, Default, PartialEq)]
struct Found {
    items: Vec<i64>,
    more: String,
}
type Answer = Result<Found, Fail>;

/// Whether the new outcome is allowed, given that of the old engine under the
/// same budget and under a sufficient one, if that is known.
///
/// Work is an upper bound. The new engine does not charge for a prefix that it
/// skips, so it can answer where the old one gives up, but only with the
/// answer that the old one gives with enough work. `more` asks the new engine
/// again with one unit more, the most that it may need beyond the old one.
fn agrees<T: PartialEq>(
    old: &Result<T, Fail>,
    new: &Result<T, Fail>,
    enough: Option<&Result<T, Fail>>,
    more: impl FnOnce() -> Result<T, Fail>,
) -> bool {
    match (old, new) {
        _ if old == new => true,
        (Err(Fail::Budget), Err(Fail::Panic)) => false,
        (Err(Fail::Budget), _) => enough.is_none_or(|e| e == new),
        (_, Err(Fail::Budget)) => more() == *old,
        _ => false,
    }
}

/// Every `reached` call: index, used, start and the end of its part of
/// `items`, which holds the instants retained at that call.
#[derive(Clone, Debug, Default, PartialEq)]
struct Trace {
    steps: Vec<(i64, i64, i64, usize)>,
    items: Vec<i64>,
}
impl Trace {
    /// The same calls with `used` counted from where `all` has it at the first
    /// of them. A seek without COUNT starts at zero, and nothing reads it.
    fn aligned(&self, all: &Self) -> Self {
        let mut out = self.clone();
        if let Some(&(index, used, ..)) = self.steps.first() {
            let same = all.steps.iter().find(|s| s.0 == index);
            let ahead = same.map_or(0, |s| s.1 - used);
            out.steps.iter_mut().for_each(|s| s.1 += ahead);
        }
        out
    }
    /// Whether every call of `self` is in `all`, in the same order. If `whole`,
    /// none may be left out but those after the last.
    fn within(&self, all: &Self, whole: bool) -> bool {
        let mut at = 0;
        (0..self.steps.len()).all(|i| {
            let found = (at..all.steps.len())
                .take(if whole { 1 } else { usize::MAX })
                .find(|&j| step(self, i) == step(all, j));
            at = found.map_or(at, |j| j + 1);
            found.is_some()
        })
    }
    /// Whether `self` is a part of `all` without a gap, as for a scan that
    /// starts nearer to the window and stops sooner after it. With COUNT only
    /// a uniform rule may start later, and it visits the first period before it
    /// skips. The last call may be for a period past the end of `all` if the
    /// scan arrives there by a skip: a seek can go beyond UNTIL or the window,
    /// where the scan ends without a search.
    fn inside(&self, all: &Self, counted: bool, uniform: bool) -> bool {
        if counted && !uniform {
            return self.within(all, true);
        }
        let part = if counted {
            self.clone()
        } else {
            self.aligned(all)
        };
        let first = part.steps.first().is_some_and(|s| s.0 == 0);
        if first && step(&part, 0) != step(all, 0) {
            return false;
        }
        let at = usize::from(first && counted);
        let rest = &part.steps[at..];
        let past = |s: &(i64, i64, i64, usize)| all.steps.last().is_some_and(|l| l.0 < s.0);
        match rest {
            [] => true,
            [one] if past(one) => true,
            _ => {
                let from = (0..all.steps.len()).find(|&j| step(&part, at) == step(all, j));
                let same = |j| (0..rest.len()).all(|i| step(&part, at + i) == step(all, j + i));
                from.is_some_and(same)
            }
        }
    }
    /// Whether `self` is `all` from some call on, or if `cut` the start of that.
    fn ends(&self, all: &Self, cut: bool) -> bool {
        let same = |from| (0..self.steps.len()).all(|i| step(self, i) == step(all, from + i));
        let from = (0..all.steps.len()).find(|&j| step(self, 0) == step(all, j));
        from.is_some_and(|j| same(j) && (cut || j + self.steps.len() == all.steps.len()))
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Call {
    Next(i64),
    AtOrAfter(i64),
    Matches(i64),
    FirstIn(i64, i64),
    Between(i64, i64, usize),
    Resume(i64, i64, i64, usize),
    FirstPage(i64, i64, usize),
    NextPage(i64, i64, String, usize),
}
impl Call {
    fn name(&self) -> &'static str {
        match self {
            Self::Next(_) => "public next",
            Self::AtOrAfter(_) => "public next_at_or_after",
            Self::Matches(_) => "public matches",
            Self::FirstIn(..) => "public first_in",
            Self::Between(..) => "public between",
            Self::Resume(..) => "public resume",
            Self::FirstPage(..) => "public first_page",
            Self::NextPage(..) => "public next_page",
        }
    }
}

struct Source<'a> {
    text: &'a str,
    basis: BasisSpec,
    zone: &'a ZoneSpec,
    policy: PolicySpec,
}

/// Panics are answers too. An engine holds no state that one could break.
fn guard<T>(run: impl FnOnce() -> Result<T, Fail>) -> Result<T, Fail> {
    panic::catch_unwind(panic::AssertUnwindSafe(run)).unwrap_or(Err(Fail::Panic))
}

// The two crates have distinct types, so the same adapter is written twice.
macro_rules! engine {
    ($module:ident, $krate:ident) => {
        mod $module {
            use super::{guard, Answer, Call, Fail, Found, Source, Trace, EPOCH, END};
            use crate::generate::{BasisSpec, ZoneSpec};
            use std::{cell::RefCell, collections::HashMap};
            use $krate::recurrence::*;

            pub struct Engine(Plan);

            impl From<Error> for Fail {
                fn from(e: Error) -> Self {
                    match e {
                        Error::BudgetExceeded => Self::Budget,
                        Error::MissingTime => Self::Missing,
                        Error::RepeatedTime => Self::Repeated,
                        Error::OutOfRange => Self::Range,
                        Error::Unsynchronized => Self::Unsynchronized,
                        e => Self::Other(format!("{e:?}")),
                    }
                }
            }
            impl From<Page> for Found {
                fn from(page: Page) -> Self {
                    Self {
                        items: page.items.into_iter().map(seconds).collect(),
                        more: page.more.map_or(String::new(), |t| seconds(t).to_string()),
                    }
                }
            }
            impl From<CursorPage> for Found {
                fn from(page: CursorPage) -> Self {
                    Self {
                        items: page.items.into_iter().map(seconds).collect(),
                        more: page.more.map_or(String::new(), |c| c.to_string()),
                    }
                }
            }
            impl From<Next> for Found {
                fn from(next: Next) -> Self {
                    let (items, more) = match next {
                        Next::At(t) => (vec![seconds(t)], "At"),
                        Next::KnownEmpty => (Vec::new(), "KnownEmpty"),
                        Next::Exhausted => (Vec::new(), "Exhausted"),
                    };
                    Self {
                        items,
                        more: more.into(),
                    }
                }
            }
            fn seconds(t: Instant) -> i64 {
                t.unix_seconds() + EPOCH
            }
            fn instant(t: i64) -> Instant {
                Instant::from_unix(t.clamp(0, END - 1) - EPOCH).unwrap()
            }
            fn zone(name: &'static str) -> Zone {
                thread_local!(static LOADED: RefCell<HashMap<&'static str, IanaZone>> =
                    RefCell::default());
                LOADED.with_borrow_mut(|all| {
                    all.entry(name)
                        .or_insert_with(|| IanaZone::load(name).expect(name))
                        .as_zone()
                })
            }

            impl Engine {
                pub fn compile(source: &Source) -> Result<Self, Fail> {
                    guard(|| {
                        let schedule = Schedule::parse(source.text)?;
                        let zone = match source.zone {
                            ZoneSpec::Utc => return Ok(Self(schedule.compile()?)),
                            ZoneSpec::Iana(name) => zone(name),
                            ZoneSpec::Table(initial, changes) => {
                                let changes: Vec<_> = changes
                                    .iter()
                                    .map(|&(at, offset)| Transition {
                                        at: instant(at),
                                        offset,
                                    })
                                    .collect();
                                Zone::new("Test/Zone", "1", *initial, &changes)?
                            }
                        };
                        assert_ne!(source.basis, BasisSpec::Utc);
                        let policy = Policy {
                            gap: [
                                Gap::Skip,
                                Gap::ShiftForward,
                                Gap::ShiftBackward,
                                Gap::Transition,
                                Gap::Error,
                            ][source.policy.gap],
                            overlap: [
                                Overlap::Earlier,
                                Overlap::Later,
                                Overlap::Both,
                                Overlap::Skip,
                                Overlap::Error,
                            ][source.policy.overlap],
                            sub_daily: if source.policy.elapsed {
                                SubDaily::Elapsed
                            } else {
                                SubDaily::LocalLabels
                            },
                        };
                        Ok(Self(schedule.compile_in(zone, policy)?))
                    })
                }
                pub fn uniform(&self) -> bool {
                    self.0.uniform()
                }
                pub fn probe(
                    &self,
                    restart: (i64, i64),
                    (lo, hi): (i64, i64),
                    cap: usize,
                    work: usize,
                    most: usize,
                    trace: &mut Trace,
                ) -> Result<Vec<i64>, Fail> {
                    trace.steps.clear();
                    trace.items.clear();
                    let Trace { steps, items } = trace;
                    let run = || Ok(self.0.probe(restart, lo..hi, cap, work, most, steps, items)?);
                    match guard(run) {
                        Err(Fail::Panic) if trace.steps.len() == most => Err(Fail::Cut),
                        answer => answer,
                    }
                }
                pub fn call(&self, call: &Call, work: usize) -> Answer {
                    let plan = &self.0;
                    let range = |lo, hi| instant(lo)..instant(hi);
                    let limits = |items| Limits { work, items };
                    guard(|| {
                        Ok(match *call {
                            Call::Next(t) => plan.next(instant(t), work)?.into(),
                            Call::AtOrAfter(t) => {
                                plan.next_at_or_after_with(instant(t), work)?.into()
                            }
                            Call::Matches(t) => Found {
                                more: plan.matches(instant(t), work)?.to_string(),
                                ..Found::default()
                            },
                            Call::FirstIn(lo, hi) => Found {
                                items: Vec::from_iter(
                                    plan.first_in(range(lo, hi), work)?.map(seconds),
                                ),
                                ..Found::default()
                            },
                            Call::Between(lo, hi, n) => {
                                plan.between(range(lo, hi), limits(n))?.into()
                            }
                            Call::Resume(lo, hi, last, n) => plan
                                .resume(range(lo, hi), instant(last), limits(n))?
                                .into(),
                            Call::FirstPage(lo, hi, n) => {
                                plan.first_page(range(lo, hi), limits(n))?.into()
                            }
                            Call::NextPage(lo, hi, ref cursor, n) => plan
                                .next_page(range(lo, hi), &cursor.parse()?, limits(n))?
                                .into(),
                        })
                    })
                }
            }
        }
    };
}
engine!(old, old_engine);
engine!(new, new_engine);

/// The restart, window and cap of a probe.
type At = ((i64, i64), (i64, i64), usize);

type Counts = BTreeMap<(&'static str, &'static str), u64>;

struct Pair {
    old: old::Engine,
    new: new::Engine,
    traces: [Trace; 2],
    counts: Counts,
    elapsed: bool,
    /// The policy steps in elapsed time and the rule ignores that. Only the
    /// new engine then takes the shortcuts of PRE_TRANSITION.
    ignored: bool,
    /// The rule steps by local labels less than a day apart in an IANA zone.
    /// The new engine then starts nearer to the window and stops sooner after
    /// it, so its trace is only a part of the old one.
    nearer: bool,
    counted: bool,
    /// The old engine finds the rule uniform. Only then may the new one skip
    /// from any restart.
    uniform: bool,
    longest: usize,
    /// The last outcomes of the old engine with enough work.
    probed: Option<(At, Result<Vec<i64>, Fail>, Trace)>,
    called: Option<(Call, Answer)>,
    /// The cursor of the new engine's last page, if it is not the old one's.
    fork: Option<String>,
}

/// The smallest budget that is enough, found or not, and a budget to use.
struct Budget {
    least: Option<usize>,
    tried: usize,
}

impl Pair {
    fn count(&mut self, group: &'static str, name: &'static str) {
        *self.counts.entry((group, name)).or_default() += 1;
    }

    /// Count the comparisons in which only one engine had enough work.
    fn note(&mut self, cut: bool, sooner: bool, later: bool, checked: bool) {
        let name = match (cut, sooner, later, checked) {
            (true, ..) => "old scan cut short where new skips more",
            (_, true, _, true) => "only new answers, as old does with more",
            (_, true, _, false) => "only new answers, not checked",
            (_, _, true, _) => "new needs one unit more",
            _ => return,
        };
        self.count("work", name);
    }

    /// Run a probe on both sides. The error describes a difference.
    fn probe(
        &mut self,
        kind: &'static str,
        restart: (i64, i64),
        window: (i64, i64),
        cap: usize,
        work: usize,
    ) -> Result<Option<Vec<i64>>, String> {
        let [a, b] = &mut self.traces;
        let old = self.old.probe(restart, window, cap, work, self.longest, a);
        let new = self.new.probe(restart, window, cap, work, self.longest, b);
        let name = match &old {
            Ok(items) if items.is_empty() => "empty",
            Ok(_) => "items",
            Err(e) => e.name(),
        };
        let at = (restart, window, cap);
        if old != Err(Fail::Budget) {
            self.probed = Some((at, old.clone(), a.clone()));
        }
        let known = self.probed.as_ref().filter(|p| p.0 == at);
        let mut spare = Trace::default();
        let more = || {
            let work = work.saturating_add(1);
            self.new
                .probe(restart, window, cap, work, self.longest, &mut spare)
        };
        // Near the window, and from a restart past period one, only the new
        // engine skips. The old one can be cut short in a scan that the new
        // one skips.
        let jumped = b.steps.first().is_some_and(|s| s.0 > restart.0);
        let jumped = self.uniform && restart.0 > 1 && jumped;
        let skips = self.ignored || self.nearer || jumped;
        let stopped = known.is_some_and(|p| p.1 == Err(Fail::Cut));
        let cut = skips && (old == Err(Fail::Cut) || stopped);
        let same = if cut {
            new != Err(Fail::Panic)
        } else {
            // A scan that ends for lack of work leaves the start of a trace.
            let full = known.map_or(&*a, |p| &p.2);
            let traced = match (&old, &new) {
                _ if skips && known.is_none() => true,
                _ if self.ignored => b.within(full, false),
                _ if self.nearer => b.inside(full, self.counted, self.uniform),
                _ if jumped => b.ends(full, new == Err(Fail::Budget)),
                (Err(Fail::Budget), _) if known.is_none() => a.within(b, true) || b.within(a, true),
                (_, Err(Fail::Budget)) => b.within(full, true),
                _ => b == full,
            };
            traced && agrees(&old, &new, known.map(|p| &p.1), more)
        };
        let sooner = old == Err(Fail::Budget) && new != old;
        let (later, checked) = (new == Err(Fail::Budget) && new != old, known.is_some());
        self.count("comparisons", kind);
        self.count("probe outcomes", name);
        if same {
            self.note(cut, sooner, later, checked);
            return Ok(old.ok());
        }
        let [a, b] = &self.traces;
        let mut text = format!(
            "{kind}: restart {restart:?}, window {}..{} ({} to {}), cap {cap}, work {work}\n",
            window.0,
            window.1,
            stamp(window.0),
            stamp(window.1),
        );
        text += &format!("old: {}\nnew: {}\n", brief(&old), brief(&new));
        let at = (0..a.steps.len().max(b.steps.len()))
            .find(|&i| step(a, i) != step(b, i))
            .map_or("reached: equal".to_owned(), |i| {
                format!(
                    "reached call {i} of {} and {}, as (index, used, start, retained)\n\
                     old: {}\nnew: {}",
                    a.steps.len(),
                    b.steps.len(),
                    brief(&step(a, i)),
                    brief(&step(b, i)),
                )
            });
        Err(text + &at)
    }

    fn call(&mut self, call: &Call, work: usize) -> Result<Option<Found>, String> {
        let old = self.old.call(call, work);
        let mut new = self.new.call(call, work);
        self.fork = None;
        // The new engine skips a uniform rule from any restart, so its next cursor can name
        // another one. `compare` checks that it leads to the same page.
        let known = self.called.as_ref().filter(|c| c.0 == *call);
        let full = old.as_ref().ok().or(known.and_then(|c| c.1.as_ref().ok()));
        if let (Call::NextPage(..), Some(a), Ok(b)) = (call, full, &mut new) {
            if self.uniform && a.more != b.more && unplaced(&a.more) == unplaced(&b.more) {
                self.fork = Some(std::mem::replace(&mut b.more, a.more.clone()));
            }
        }
        self.count("comparisons", call.name());
        if old != Err(Fail::Budget) {
            self.called = Some((call.clone(), old.clone()));
        }
        let known = self.called.as_ref().filter(|c| c.0 == *call);
        let more = || self.new.call(call, work.saturating_add(1));
        if agrees(&old, &new, known.map(|c| &c.1), more) {
            let sooner = old == Err(Fail::Budget) && new != old;
            let (later, checked) = (new == Err(Fail::Budget) && new != old, known.is_some());
            self.note(false, sooner, later, checked);
            let name = old.as_ref().err().map_or("answer", Fail::name);
            self.count("public outcomes", name);
            return Ok(old.ok());
        }
        Err(format!(
            "{call:?}, work {work}\nold: {}\nnew: {}",
            brief(&old),
            brief(&new)
        ))
    }

    /// Whether the old engine finds `work` too small. Leaves its trace.
    fn short(&mut self, at: At, work: usize) -> bool {
        let answer = self
            .old
            .probe(at.0, at.1, at.2, work, self.longest, &mut self.traces[0]);
        answer == Err(Fail::Budget)
    }

    fn settle(&mut self, at: At) -> Budget {
        let mut low = None;
        let mut high = 32;
        while self.short(at, high) {
            if (self.elapsed && high > self.longest) || high > 1 << 60 {
                return Budget {
                    least: None,
                    tried: high,
                };
            }
            low = Some(high);
            high *= if high < 1 << 14 { 8 } else { 64 };
        }
        // The trace tells the debit apart from explicit dates and the
        // candidates of the last period. Search outwards from there.
        let guess = debit(&self.traces[0]);
        if low.is_none_or(|l| guess > l) && guess < high {
            if self.short(at, guess) {
                low = Some(guess);
                let mut step = 1;
                while guess + step < high {
                    if !self.short(at, guess + step) {
                        high = guess + step;
                        break;
                    }
                    low = Some(guess + step);
                    step *= 2;
                }
            } else {
                high = guess;
                let mut step = 1;
                while guess >= step && low.is_none_or(|l| guess - step > l) {
                    if self.short(at, guess - step) {
                        low = Some(guess - step);
                        break;
                    }
                    high = guess - step;
                    step *= 2;
                }
            }
        }
        while high > low.map_or(0, |l| l + 1) {
            let middle = low.map_or(high / 2, |l| l + (high - l) / 2);
            if self.short(at, middle) {
                low = Some(middle);
            } else {
                high = middle;
            }
        }
        Budget {
            least: Some(high),
            tried: high,
        }
    }

    /// Compare a probe at the least sufficient budget and around it.
    fn budgets(
        &mut self,
        rng: &mut Rng,
        kind: &'static str,
        at: At,
    ) -> Result<(Budget, Vec<i64>, Trace), String> {
        let budget = self.settle(at);
        let (restart, window, cap) = at;
        let first = self.probe(kind, restart, window, cap, budget.tried)?;
        let trace = self.traces[0].clone();
        let mut works = BTreeSet::new();
        if budget.least.is_some() {
            self.count("budgets", "least sufficient budget found");
            if budget.tried > 0 {
                works.extend([0, 1.min(budget.tried - 1), budget.tried - 1]);
                works.insert(rng.range(0, budget.tried as i64 - 1) as usize);
            }
            works.insert(rng.pick(&[usize::MAX, budget.tried + 1, 2 * budget.tried + 1000]));
        } else {
            self.count("budgets", "elapsed scan cut short");
            works.extend([0, 1, rng.range(2, budget.tried as i64) as usize]);
        }
        for work in works {
            self.probe(kind, restart, window, cap, work)?;
        }
        Ok((budget, first.unwrap_or_default(), trace))
    }
}

/// Work spent up to the last reached period, apart from explicit dates and
/// from candidates that spent no COUNT.
fn debit(trace: &Trace) -> usize {
    let Some(&(index, used, ..)) = trace.steps.first() else {
        return 0;
    };
    // A ranked or seeking start is free. Whole weekday cycles are not.
    let start = if used > 0 && index != used { index } else { 0 };
    let later = |w: &[(i64, i64, i64, usize)]| (w[1].0 - w[0].0).max(w[1].1 - w[0].1);
    (start + trace.steps.windows(2).map(later).sum::<i64>()).max(0) as usize
}

fn step(trace: &Trace, i: usize) -> Option<(i64, i64, i64, &[i64])> {
    let &(index, used, start, end) = trace.steps.get(i)?;
    let from = i.checked_sub(1).map_or(0, |i| trace.steps[i].3);
    Some((index, used, start, &trace.items[from..end]))
}

fn stamp(t: i64) -> String {
    if (0..END).contains(&t) {
        generate::label(t)
    } else {
        "outside".into()
    }
}

fn brief(value: &impl std::fmt::Debug) -> String {
    let text = format!("{value:?}");
    match text.char_indices().nth(600) {
        Some((i, _)) => format!("{} ... ({} bytes)", &text[..i], text.len()),
        None => text,
    }
}

struct Shape {
    elapsed: bool,
    weekday_cycle: bool,
    limit: Option<i64>,
}

/// Name the start strategy that a trace from DTSTART shows.
fn strategy(draft: &Draft, shape: &Shape, trace: &Trace) -> &'static str {
    let utc = matches!(draft.zone, ZoneSpec::Utc);
    let Some(&(index, used, ..)) = trace.steps.first() else {
        return match (shape.elapsed, draft.parts.is_empty()) {
            (true, true) => "elapsed steps, plain",
            (true, false) if shape.limit.is_some() => "elapsed steps, filtered with COUNT",
            (true, false) => "elapsed steps, filtered",
            _ => "no period reached",
        };
    };
    if shape.limit.is_none() {
        return match (index, used) {
            (0, _) => "uncounted from DTSTART",
            (i, u) if i == u => "ranked UTC grid, no COUNT",
            _ if utc => "uncounted seek, UTC",
            _ => "uncounted seek, zone",
        };
    }
    if index > 0 {
        return match (index == used && !shape.weekday_cycle, utc) {
            (true, _) => "ranked UTC grid, COUNT",
            (_, true) => "weekday cycle skip, UTC",
            _ => "weekday cycle skip, IANA",
        };
    }
    match (skip(trace), utc) {
        (Some(_), true) => "uniform skip, UTC",
        (Some(_), false) => "uniform skip, IANA",
        _ if shape.weekday_cycle => "weekday cycle rule, no skip",
        _ => "counted scan",
    }
}

/// The uniform skip leaves a jump in the index. Find the step after it.
fn skip(trace: &Trace) -> Option<usize> {
    let jump = |w: &[(i64, i64, i64, usize)]| w[1].0 - w[0].0 > 1;
    trace.steps.windows(2).position(jump).map(|i| i + 1)
}

/// The restart in a cursor text, and its last instant.
fn restart_of(cursor: &str) -> ((i64, i64), i64) {
    let fields: Vec<_> = cursor.split('.').collect();
    let hex = |i: usize| i64::from_str_radix(fields[i], 16).unwrap();
    ((hex(7), hex(8)), hex(6))
}

/// A cursor text without its restart and check field.
fn unplaced(cursor: &str) -> Vec<&str> {
    cursor.split('.').take(7).collect()
}

/// The same cursor with another restart and a correct check field.
fn forge(cursor: &str, period: i64, used: i64) -> String {
    let fields: Vec<_> = cursor.split('.').collect();
    let body = format!("{}.{period:x}.{used:x}", fields[..7].join("."));
    let check = body
        .bytes()
        .fold(0x6c62272e07bb014262b821756295c58d_u128, |h, b| {
            (h ^ u128::from(b)).wrapping_mul(0x1000000000000000000013b)
        });
    format!("{body}.{check:x}")
}

struct Failure {
    case: u64,
    schedule: String,
    difference: String,
}

/// Try single BYSETPOS values until DTSTART is one of the selected slots.
fn position(rng: &mut Rng, draft: &mut Draft, policy: PolicySpec) {
    let mut order: Vec<i64> = (1..=6).flat_map(|n| [n, -n]).collect();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.range(0, i as i64) as usize);
    }
    for p in order {
        draft.positions = Some(p.to_string());
        let text = draft.text(Some(&draft.rule()), "", &[], &[]);
        let source = Source {
            text: &text,
            basis: draft.basis,
            zone: &draft.zone,
            policy,
        };
        if old::Engine::compile(&source).err() != Some(Fail::Unsynchronized) {
            let mut all = vec![p];
            for _ in 0..rng.range(0, 2) {
                all.push(rng.pick(&[1, 2, 3, 7, 31, 366, -1, -2, -5]));
            }
            draft.positions = Some(all.iter().map(i64::to_string).collect::<Vec<_>>().join(","));
            return;
        }
    }
    draft.positions = None;
}

fn describe(source: &Source) -> String {
    format!(
        "{}zone {:?}\npolicy {:?} (indexes into Gap and Overlap)",
        source.text, source.zone, source.policy
    )
}

fn run_case(seed: u64, case: u64, counts: &mut Counts, show: bool) -> Result<(), Box<Failure>> {
    let rng = &mut Rng::new(seed, case);
    let far = if rng.chance(6) { 8 } else { 1 };
    let longest = LONGEST_SCAN.map(|n| n * far);
    let mut draft = draw(rng, &longest);
    let nearer = draft.freq < 3
        && draft.stride < DAY
        && !draft.policy.elapsed
        && matches!(draft.zone, ZoneSpec::Iana(_));
    let mut longest = longest[draft.freq];
    if nearer {
        // The old engine reads a day of periods on both sides of a window.
        // Let it finish, or no answer would be checked. The least interval of
        // a SECONDLY rule that can finish is about 40.
        let around = (2 * DAY / draft.stride) as usize;
        longest += if around <= 4500 { around } else { 0 };
    }
    if draft.wants_positions {
        let policy = draft.policy;
        position(rng, &mut draft, policy);
    }
    let mut tally = |group, name| *counts.entry((group, name)).or_default() += 1;
    tally("generator", "cases");

    // Ask the old engine for the occurrences and the rank near the target.
    let rule = draft.rule();
    let endless = if draft.counted {
        ";COUNT=2147483647"
    } else {
        ""
    };
    let text = draft.text(Some(&rule), endless, &[], &[]);
    let source = |text| Source {
        text,
        basis: draft.basis,
        zone: &draft.zone,
        policy: draft.policy,
    };
    let (mut items, mut ranks) = (Vec::new(), Vec::new());
    if let Ok(plan) = old::Engine::compile(&source(&text)) {
        let mut trace = Trace::default();
        let from = match draft.change {
            Some(at) if rng.chance(50) => at - rng.range(0, 7200),
            _ => draft.target - DAY,
        };
        let window = (from.clamp(0, END), END);
        let elapsed = draft.policy.elapsed && draft.freq < 3;
        let work = if elapsed { longest } else { usize::MAX };
        items = plan
            .probe((0, 0), window, 12, work, longest, &mut trace)
            .unwrap_or_default();
        ranks = trace.steps.iter().map(|s| s.1).collect();
        if elapsed && draft.parts.is_empty() {
            let rank = (draft.target - draft.start) / draft.stride;
            ranks = (rank..rank + 8).collect();
        }
    }

    // Choose the end of the rule, explicit dates and the final text.
    let end = if draft.counted {
        let n = match rng.weighted(&[60, 12, 8, 20]) {
            0 if !ranks.is_empty() => {
                let late = ranks.len() - ranks.len().min(12);
                let from = if rng.chance(50) { late } else { 0 };
                rng.pick(&ranks[from..]) + rng.range(-3, 4)
            }
            1 => rng.range(1, 6),
            2 => rng.range(1, 100),
            _ => rng.pick(&[100_000, 10_000_000, 2_147_483_647]),
        };
        format!(";COUNT={}", n.clamp(1, 2_147_483_647))
    } else if rng.chance(45) {
        let t = if let Some(t) = draft.near_change(rng) {
            t
        } else if rng.chance(70) && !items.is_empty() {
            rng.pick(&items) + rng.pick(&[-1, 0, 0, 1])
        } else {
            draft.target + rng.range(-DAY, 5 * draft.stride)
        };
        draft.until(t.max(draft.start))
    } else {
        String::new()
    };
    let mut dates = |percent| {
        if rng.chance(percent) {
            draft.dates(rng, &items)
        } else {
            Vec::new()
        }
    };
    let (add, remove) = (dates(25), dates(25));
    let no_rule = rng.chance(1);
    let text = draft.text((!no_rule).then_some(&rule), &end, &add, &remove);
    let source = source(&text);
    if show {
        println!("case {case}: {:?}\n{}", draft.profile, describe(&source));
    }
    let failure = |difference| {
        Box::new(Failure {
            case,
            schedule: describe(&source),
            difference,
        })
    };

    let (old, new) = match (old::Engine::compile(&source), new::Engine::compile(&source)) {
        (Ok(old), Ok(new)) => (old, new),
        (old, new) => {
            let (old, new) = (old.err(), new.err());
            if old != new {
                return Err(failure(format!("compile\nold: {old:?}\nnew: {new:?}")));
            }
            tally("rejected by both", old.unwrap().name());
            return Ok(());
        }
    };
    tally("generator", "accepted");
    let shape = Shape {
        elapsed: draft.policy.elapsed && draft.freq < 3 && !no_rule,
        weekday_cycle: draft.profile == Profile::Cycle,
        limit: end
            .strip_prefix(";COUNT=")
            .filter(|_| !no_rule)
            .map(|n| n.parse().unwrap()),
    };
    let mut pair = Pair {
        uniform: old.uniform(),
        old,
        new,
        traces: Default::default(),
        counts: std::mem::take(counts),
        elapsed: shape.elapsed,
        ignored: draft.policy.elapsed && !shape.elapsed,
        nearer,
        counted: shape.limit.is_some(),
        longest,
        probed: None,
        called: None,
        fork: None,
    };
    let windows = [3, 3, 3, 3, 3, 2, 1][draft.freq];
    let result = (0..windows).try_for_each(|_| compare(rng, &mut pair, &draft, &shape, &items));
    *counts = pair.counts;
    result.map_err(failure)
}

fn compare(
    rng: &mut Rng,
    pair: &mut Pair,
    draft: &Draft,
    shape: &Shape,
    items: &[i64],
) -> Result<(), String> {
    let window = draft.window(rng, items);
    let (lo, hi) = window;
    let cap = rng.pick(&[1, 1, 2, 2, 3, 4, 6, 11, 31, 101]);
    let (budget, found, trace) = pair.budgets(rng, "probe from DTSTART", ((0, 0), window, cap))?;
    let kind = strategy(draft, shape, &trace);
    pair.count("start strategy", kind);
    if let (Some(limit), Some(last)) = (shape.limit, trace.steps.last()) {
        if last.1 >= limit {
            pair.count("coverage", "window reaches the end of COUNT");
        }
        if last.1 >= limit && skip(&trace).is_some() {
            pair.count("coverage", "uniform skip and the end of COUNT");
        }
    }
    // Two whole periods after the skip tell how many labels each one spends.
    if let (Some(at), Some(_)) = (skip(&trace), shape.limit) {
        if let [a, b, ..] = trace.steps[at..] {
            let name = match b.1 - a.1 {
                0 => "uniform skip, no candidates each",
                1 => "uniform skip, one candidate each",
                _ => "uniform skip, several candidates each",
            };
            pair.count("coverage", name);
        }
    }

    // Restarts. Cursors of this plan and window can hold those of the trace.
    let limit = shape.limit.unwrap_or(12);
    let mut restarts: Vec<(&'static str, (i64, i64))> = Vec::new();
    let real: Vec<_> = trace.steps.iter().filter(|s| s.0 > 0).collect();
    for _ in 0..2 {
        if !real.is_empty() {
            let s = rng.pick(&real);
            restarts.push(("probe restart from a trace", (s.0, s.1)));
        }
    }
    let used = rng.range(0, limit);
    let used = rng.pick(&[0, 1, limit - 1, limit, used, used.min(9)]);
    restarts.push(("probe restart at 1", (1, used)));
    let used = rng.range(0, limit);
    restarts.push((
        "probe restart at a small index",
        (rng.range(2, 40), rng.pick(&[used, used.min(20)])),
    ));
    for (name, restart) in restarts {
        // A next page starts after an item of the page before.
        let lo = match found.first() {
            Some(_) if rng.chance(50) => rng.pick(&found) + 1,
            _ => lo,
        };
        let at = (restart, (lo, hi), cap);
        let (_, _, trace) = pair.budgets(rng, name, at)?;
        if restart.0 == 1 && shape.limit.is_some() && trace.steps.first().is_some_and(|s| s.0 > 1) {
            pair.count("coverage", "uniform skip after a restart at 1");
        }
        if !shape.elapsed && !trace.steps.is_empty() {
            pair.count("coverage", "restart taken");
        }
    }

    // Public queries take instants, which exclude END.
    let (lo, hi) = (lo.min(END - 1), hi.min(END - 1));
    let enough = budget.tried.saturating_add(pair.longest);
    let near = |rng: &mut Rng| {
        let below = rng.range(0, budget.tried.min(1 << 40) as i64) as usize;
        let one = budget.tried.saturating_sub(1);
        rng.pick(&[budget.tried, one, budget.tried, one, below, 0, 1])
    };
    let n = (cap - 1).max(1);
    let hit = match found.first() {
        Some(_) if rng.chance(70) => rng.pick(&found),
        _ => lo,
    };
    for call in [
        Call::Between(lo, hi, n),
        Call::Next(lo),
        Call::AtOrAfter(lo),
        Call::Matches(hit),
        Call::FirstIn(lo, hi),
        Call::Resume(lo, hi, hit, n),
    ] {
        pair.call(&call, enough)?;
        let work = near(rng);
        pair.call(&call, work)?;
    }
    // The least budget of a successor differs from that of the window.
    for (call, window) in [
        (Call::AtOrAfter(lo), (lo, END)),
        (Call::Matches(hit), (hit, hit + 1)),
    ] {
        let budget = pair.settle(((0, 0), window, 1));
        if let Some(least) = budget.least {
            pair.call(&call, least)?;
            if least > 0 {
                pair.call(&call, least - 1)?;
            }
        }
    }

    // Read the whole window in pages, each cursor taken from the old engine.
    let n = if rng.chance(60) {
        n
    } else {
        rng.range(1, 5) as usize
    };
    let mut page = pair.call(&Call::FirstPage(lo, hi, n), enough)?;
    let work = near(rng);
    pair.call(&Call::FirstPage(lo, hi, n), work)?;
    let mut fork: Option<String> = None;
    for turn in 0..12 {
        let cursor = match page {
            Some(Found { more, .. }) if !more.is_empty() => more,
            _ => break,
        };
        pair.count("coverage", "page with a cursor");
        let (restart, last) = restart_of(&cursor);
        if restart.0 > 0 {
            pair.count("coverage", "cursor with a restart");
        }
        let call = Call::NextPage(lo, hi, cursor.clone(), n);
        if turn < 3 {
            let at = (restart, (last + 1, hi), n + 1);
            if let Some(least) = pair.settle(at).least {
                pair.call(&call, least)?;
                if least > 0 {
                    pair.call(&call, least - 1)?;
                }
            }
            pair.call(&Call::Resume(lo, hi, last, n), enough)?;
            // Restarts that the check in next_page may accept or refuse.
            let period = rng.pick(&[1, 1, 2, restart.0, restart.0 + 1, restart.0 + 40]);
            let used = rng.range(0, limit);
            let used = rng.pick(&[0, 1, restart.1, limit, limit + 1, used]);
            let forged = forge(&cursor, period, used);
            // Only from a restart at 1 do both engines skip. From a later one
            // the old engine scans, so do not let it go far.
            let work = if period == 1 { enough } else { pair.longest };
            pair.call(&Call::NextPage(lo, hi, forged, n), work)?;
        }
        page = pair.call(&call, enough)?;
        let next = pair.fork.take();
        if let (Some(other), Some(page)) = (fork, &page) {
            pair.count("coverage", "page from the new engine's own cursor");
            let mine = pair
                .new
                .call(&Call::NextPage(lo, hi, other.clone(), n), enough);
            let same = matches!(&mine, Ok(found) if found.items == page.items
                && unplaced(&found.more) == unplaced(&page.more));
            if !same {
                return Err(format!(
                    "{call:?} and the new cursor {other}\nold: {}\nnew: {}",
                    brief(page),
                    brief(&mine)
                ));
            }
        }
        fork = next;
    }
    Ok(())
}

fn number(name: &str, default: u64) -> u64 {
    env::var(name).map_or(default, |v| {
        v.parse().unwrap_or_else(|e| panic!("{name}={v}: {e}"))
    })
}

fn main() {
    assert_eq!(civil(EPOCH / DAY), (1970, 1, 1));
    let seed = number("COLLECTOR_SEED", SEED);
    let one = env::var("COLLECTOR_CASE").is_ok();
    let first = number("COLLECTOR_CASE", 0);
    let cases = if one {
        1
    } else {
        number("COLLECTOR_CASES", CASES)
    };
    let cores = thread::available_parallelism().map_or(1, |n| n.get() as u64);
    let threads = number("COLLECTOR_THREADS", cores).clamp(1, cases.max(1));
    println!("COLLECTOR_SEED={seed} COLLECTOR_CASES={cases} threads={threads}");
    // Panics are compared, and a difference is reported with its case.
    let hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if one && !info.to_string().contains("steps.len() < most") {
            eprintln!("{info}");
        }
    }));
    let began = Timer::now();
    let (next, stop) = (AtomicU64::new(first), AtomicBool::new(false));
    // Cases are handed out in order and each one is finished, so the least
    // failing case does not depend on the number of threads.
    let work = || {
        let mut counts = Counts::new();
        let mut failures = Vec::new();
        while !stop.load(Relaxed) {
            let case = next.fetch_add(1, Relaxed);
            if case >= first + cases {
                break;
            }
            if let Err(failure) = run_case(seed, case, &mut counts, one) {
                stop.store(true, Relaxed);
                failures.push(failure);
            }
        }
        (counts, failures)
    };
    let mut counts = Counts::new();
    let mut failures = Vec::new();
    thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        for worker in workers {
            let (part, failed) = worker.join().expect("the runner itself panicked");
            for (key, n) in part {
                *counts.entry(key).or_default() += n;
            }
            failures.extend(failed);
        }
    });
    panic::set_hook(hook);

    let mut group = "";
    for ((name, item), n) in &counts {
        if *name != group {
            println!("{name}");
            group = name;
        }
        println!("  {n:>10}  {item}");
    }
    let get = |item| counts.get(&("generator", item)).copied().unwrap_or(0);
    println!(
        "accept rate {:.1}%, {:.1} s",
        100.0 * get("accepted") as f64 / get("cases").max(1) as f64,
        began.elapsed().as_secs_f64()
    );
    if let Some(f) = failures.iter().min_by_key(|f| f.case) {
        println!(
            "\nDIFFERENCE in case {} of seed {seed}\n{}\n{}\n\n\
             replay: COLLECTOR_SEED={seed} COLLECTOR_CASE={} mise run compare-collector",
            f.case, f.schedule, f.difference, f.case
        );
        std::process::exit(1);
    }
    println!("no difference in {} cases", get("cases"));
}
