//! Standalone Kani translation unit. Include the production query methods
//! verbatim, supplying only the dependencies at the collector boundary.
#![allow(dead_code, unexpected_cfgs)]
extern crate self as alloc;
#[cfg(not(collector_page_model))]
pub mod vec {
    pub use std::vec::Vec;
}
// Only the page result uses this type. Model collection in iteration
// order and reject a third item instead of truncating the result.
#[cfg(collector_page_model)]
pub mod vec {
    #[derive(Debug, PartialEq, Eq)]
    pub struct Vec<T>(pub Option<T>, pub Option<T>);
    impl<T> FromIterator<T> for Vec<T> {
        fn from_iter<I: IntoIterator<Item = T>>(values: I) -> Self {
            let mut it = values.into_iter();
            let result = Self(it.next(), it.next());
            assert!(it.next().is_none());
            result
        }
    }
}
pub mod boxed {
    pub use std::boxed::Box;
}
pub mod sync {
    pub use std::sync::Arc;
}
pub mod collections;
mod reason;
use reason::Reason;
#[derive(Debug, PartialEq, Eq)]
enum Error {
    MissingZone,
    Invalid(Reason),
    InputLimit,
    BudgetExceeded,
    MissingTime,
    RepeatedTime,
    OutOfRange,
    Unsupported(Reason),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Instant(i64);
#[derive(Debug, Clone, PartialEq)]
enum Basis {
    Utc,
    Floating,
    Zoned(String),
    Date,
}
mod resolution;
mod zone;
use resolution::{Policy, PRE_TRANSITION};
use zone::Zone;
#[derive(Debug, Clone)]
struct Schedule {
    basis: Basis,
    start: Option<i64>,
    rule: Option<Rule>,
    #[cfg(collector_explicit_model)]
    additions: [i64; 1],
    #[cfg(not(collector_explicit_model))]
    additions: Vec<i64>,
    #[cfg(collector_explicit_model)]
    exceptions: [i64; 1],
    #[cfg(not(collector_explicit_model))]
    exceptions: Vec<i64>,
}
impl Schedule {
    // No query for starts reads the periods of a fragment.
    fn ends_of_periods(&self) -> Option<&()> {
        None
    }
}
mod calendar {
    pub const DAY: i64 = 86400;
    pub const END: i64 = 315537897600;
    pub type Date = ();
    pub fn date(_: i64) {}
}
mod rule {
    #[cfg(collector_ranked_model)]
    #[derive(Debug, Copy, Clone)]
    pub enum Freq {
        Secondly,
        Minutely,
        Hourly,
        Daily,
        Weekly,
        Monthly,
        Yearly,
    }
    #[derive(Debug, Clone, Copy)]
    pub enum Until {
        Utc(super::Instant),
        Date(i64),
        Floating(i64),
    }
}
#[derive(Debug, Clone)]
struct Rule {
    #[cfg(collector_ranked_model)]
    freq: rule::Freq,
    #[cfg(collector_ranked_model)]
    interval: u32,
    until: Option<rule::Until>,
    count: Option<u32>,
    #[cfg(not(collector_ranked_model))]
    ticks: [i64; 3],
}
impl Rule {
    // The synthetic ticks need not be uniform. Ranked UTC queries use
    // their existing shortcut. Neither model proves the uniform skip.
    fn uniform(&self, _: ()) -> bool {
        false
    }
    fn weekday_cycle(&self, _: i64) -> Option<u8> {
        None
    }
    fn plain(&self) -> bool {
        cfg!(collector_ranked_model)
    }
    fn product(&self, _seed: i64, _: (), p: period::Period) -> Option<Product<'_>> {
        #[cfg(collector_daily_clock)]
        if matches!(self.freq, rule::Freq::Daily) {
            return Some(Product(p.start + _seed % calendar::DAY, Default::default()));
        }
        Some(Product(p.start, Default::default()))
    }
}
struct Product<'a>(i64, std::marker::PhantomData<&'a ()>);
impl Product<'_> {
    fn len(&self) -> usize {
        1
    }
    fn label(&self, i: usize) -> i64 {
        assert!(i == 0);
        self.0
    }
}
type RRule = Rule;
#[cfg(not(collector_ranked_model))]
mod period {
    pub(super) use super::Product;
    pub struct Period {
        pub start: i64,
    }
    pub struct Grid([i64; 3]);
    impl Grid {
        pub fn new(rule: &super::Rule, _: i64) -> Self {
            Self(rule.ticks)
        }
        pub fn fixed(&self) -> bool {
            false
        }
        pub fn plain_tick(&self, _: i64, _: i64) -> Option<i64> {
            unreachable!()
        }
        pub fn first_grid_hit(&self, _: i64, _: i64) -> i64 {
            unreachable!()
        }
        pub fn seek(&self, _: i64) -> i64 {
            0
        }
        pub fn period(&self, i: i64) -> Option<Period> {
            self.0
                .get(i as usize)
                .filter(|&&t| t < super::calendar::END)
                .map(|&start| Period { start })
        }
    }
}
#[cfg(collector_ranked_model)]
mod period {
    pub(super) use super::Product;
    use super::{
        calendar::{DAY, END},
        rule::Freq::*,
        Rule as RRule,
    };
    impl RRule {
        fn week(&self, _: i64) -> i64 {
            unreachable!()
        }
    }
    fn month(_: i64) -> i64 {
        unreachable!()
    }
    fn month_start(_: i64) -> i64 {
        unreachable!()
    }
    include!("grid.rs");
}
// No harness makes a search for spans. It has no value here, so the case of
// `Retained` that holds one is unreachable. Spans are tested, not modeled.
mod length {
    use super::{Policy, Zone};
    pub struct Ends<'a> {
        pub zone: Option<&'a Zone>,
        pub policy: Policy,
        pub date: bool,
        pub periods: Option<&'a ()>,
    }
}
mod spans {
    use super::{length::Ends, resolution::Mapping, Error};
    #[derive(PartialEq)]
    enum Never {}
    pub trait Collect {
        fn missing(&self) -> usize;
    }
    #[derive(PartialEq)]
    pub struct Items(Never);
    impl Collect for Items {
        fn missing(&self) -> usize {
            match self.0 {}
        }
    }
    #[derive(PartialEq)]
    pub struct Search<I = Items> {
        pub least: i64,
        pub items: I,
        never: Never,
    }
    impl<I: Collect> Search<I> {
        pub fn stop(&self) -> i64 {
            match self.never {}
        }
        pub fn insert(&mut self, _: i64) {
            match self.never {}
        }
        pub fn reject(&mut self, _: Mapping, _: Error) {
            match self.never {}
        }
        pub fn cutoff(&self) -> i64 {
            match self.never {}
        }
        pub fn next(&mut self, _: i64) -> Result<Option<i64>, Error> {
            match self.never {}
        }
        pub fn take(&mut self, _: i64, _: Ends<'_>, _: &mut usize) -> Result<bool, Error> {
            match self.never {}
        }
        pub fn unread(&self) -> Option<i64> {
            match self.never {}
        }
        pub fn read(&mut self, _: Option<i64>) {
            match self.never {}
        }
    }
}
// These models use local labels only. Elapsed steps are tested, not modeled.
mod elapsed {
    use super::{Error, Policy, Rule, Zone};
    pub struct Steps<'a> {
        pub stop: i64,
        zone: &'a Zone,
    }
    impl<'a> Steps<'a> {
        pub fn apply(_: &Rule, _: Policy) -> bool {
            false
        }
        pub fn new(
            _: &Rule,
            _: Option<&'a Zone>,
            policy: Policy,
            _: i64,
        ) -> Result<Option<Self>, Error> {
            assert!(policy.sub_daily == super::resolution::SubDaily::LocalLabels);
            Ok(None)
        }
        pub fn at(&self, _: i64) -> i64 {
            unreachable!()
        }
        pub fn seek(&self, _: i64) -> i64 {
            unreachable!()
        }
        pub fn admits(&self, _: &Rule, _: i64) -> Result<bool, Error> {
            unreachable!()
        }
    }
}
mod query {
    include!(env!("OCCURA_QUERY"));
    #[cfg(all(collector_ranked_model, collector_page_model))]
    #[kani::proof]
    #[kani::unwind(4)]
    fn gap_collision() {
        let width: i32 = kani::any();
        let clock: i64 = kani::any();
        let work: usize = kani::any();
        let resume: bool = kani::any();
        let three: bool = kani::any();
        let omit_first: bool = kani::any();
        let omit_last: bool = kani::any();
        let d = i64::from(width);
        kani::assume(1 <= width && width < 86400 && 0 <= clock && clock < d);
        let seed = 86400 + clock;
        let changes = [super::zone::Transition {
            at: Instant(86400),
            offset: width,
        }];
        let zone = Zone::new("test", "1", 0, &changes).unwrap();
        let mut exceptions = std::vec::Vec::with_capacity(2);
        if omit_first {
            // Either local label must suppress the shared instant.
            exceptions.push(if kani::any() { seed } else { seed + d });
        }
        if omit_last {
            exceptions.push(seed + 2 * d);
        }
        let s = Schedule {
            start: Some(seed),
            basis: Basis::Floating,
            rule: Some(super::Rule {
                freq: super::rule::Freq::Secondly,
                interval: width as u32,
                until: None,
                count: Some(if three { 3 } else { 2 }),
            }),
            additions: std::vec::Vec::new(),
            exceptions,
        };
        let plan: Plan = s.plan_in(zone, PRE_TRANSITION).unwrap();
        assert!(plan.removed.contains(&seed) == omit_first);
        assert!(plan.removed.contains(&(seed + d)) == omit_last);
        assert!(plan.removed.len() == usize::from(omit_first) + usize::from(omit_last));
        assert!(plan.extra.is_empty());
        let window = Instant(seed)..Instant(seed + 3 * d + 1);
        let limits = Limits { items: 1, work };
        let result = if resume {
            plan.resume(window, Instant(seed), limits)
        } else {
            plan.between(window, limits)
        };
        let cost = if three { 3 } else { 2 };
        if work < cost {
            assert!(matches!(result, Err(Error::BudgetExceeded)));
            kani::cover!(resume && three && work == 2, "collision shortfall");
        } else {
            let page = result.unwrap();
            let visible = three && !omit_last;
            let hit = if resume || omit_first {
                visible.then_some(Instant(seed + d))
            } else {
                Some(Instant(seed))
            };
            let more = (!resume && !omit_first && visible).then_some(Instant(seed));
            assert!(page.items.0 == hit && page.items.1.is_none());
            assert!(page.more == more);
            kani::cover!(
                resume && visible && work == 3 && clock == d - 1,
                "after duplicate"
            );
            kani::cover!(
                !resume && more.is_some() && work == 3 && clock == 0,
                "collision lookahead"
            );
            kani::cover!(resume && !three && work == 2, "duplicate spent count");
            kani::cover!(!resume && omit_first && visible, "excluded collision");
            kani::cover!(!resume && omit_first && three && omit_last, "excluded all");
        }
    }
    #[cfg(collector_daily_clock)]
    #[kani::proof]
    #[kani::unwind(4)]
    fn daily_gap_skip() {
        let width: i32 = kani::any();
        let clock: i64 = kani::any();
        let work: usize = kani::any();
        let resume: bool = kani::any();
        let two: bool = kani::any();
        let d = i64::from(width);
        kani::assume(1 <= width && width < 86400 && 0 <= clock && clock < d);
        let seed = 86400 + clock;
        let changes = [super::zone::Transition {
            at: Instant(172800),
            offset: width,
        }];
        let zone = Zone::new("test", "1", 0, &changes).unwrap();
        let s = Schedule {
            start: Some(seed),
            basis: Basis::Floating,
            rule: Some(super::Rule {
                freq: super::rule::Freq::Daily,
                interval: 1,
                until: None,
                count: Some(if two { 2 } else { 1 }),
            }),
            additions: std::vec::Vec::new(),
            exceptions: std::vec::Vec::new(),
        };
        let plan = Plan {
            schedule: s,
            zone: Some(zone),
            policy: super::resolution::LITERAL_CLOCK,
            extra: BTreeSet::new(),
            removed: BTreeSet::new(),
        };
        let window = Instant(seed)..Instant(seed + 3 * 86400 + 1);
        let limits = Limits { items: 1, work };
        let result = if resume {
            plan.resume(window, Instant(seed), limits)
        } else {
            plan.between(window, limits)
        };
        let cost = if two { 3 } else { 1 };
        if work < cost {
            assert!(matches!(result, Err(Error::BudgetExceeded)));
            kani::cover!(resume && two && work == 2, "gap shortfall");
        } else {
            let page = result.unwrap();
            let hit = if resume {
                two.then_some(Instant(seed + 172800 - d))
            } else {
                Some(Instant(seed))
            };
            let more = (!resume && two).then_some(Instant(seed));
            assert!(page.items.0 == hit && page.items.1.is_none());
            assert!(page.more == more);
            kani::cover!(
                resume && two && work == 3 && clock == d - 1,
                "after skipped day"
            );
            kani::cover!(!resume && two && work == 3 && clock == 0, "gap lookahead");
            kani::cover!(resume && !two && work == 1, "count already spent");
        }
    }
    #[cfg(collector_daily_clock)]
    #[kani::proof]
    #[kani::unwind(3)]
    fn daily_fold_pair() {
        let width: i32 = kani::any();
        let clock: i64 = kani::any();
        let work: usize = kani::any();
        let resume: bool = kani::any();
        let two: bool = kani::any();
        let d = i64::from(width);
        kani::assume(1 <= width && width < 86400 && 0 <= clock && clock < d);
        let at = 86400;
        let seed = at + clock;
        let first = Instant(seed - d);
        let changes = [super::zone::Transition {
            at: Instant(at),
            offset: 0,
        }];
        let zone = Zone::new("test", "1", width, &changes).unwrap();
        let s = Schedule {
            start: Some(seed),
            basis: Basis::Floating,
            rule: Some(super::Rule {
                freq: super::rule::Freq::Daily,
                interval: 1,
                until: None,
                count: Some(if two { 2 } else { 1 }),
            }),
            additions: std::vec::Vec::new(),
            exceptions: std::vec::Vec::new(),
        };
        let plan = Plan {
            schedule: s,
            zone: Some(zone),
            policy: super::resolution::LITERAL_CLOCK,
            extra: BTreeSet::new(),
            removed: BTreeSet::new(),
        };
        let window = first..Instant(seed + 86401);
        let limits = Limits { items: 1, work };
        let answer = if resume {
            plan.resume(window, first, limits)
        } else {
            plan.between(window, limits)
        };
        let cost = 1 + usize::from(two && (resume || clock + d > 86400));
        if work < cost {
            assert!(matches!(answer, Err(Error::BudgetExceeded)));
            kani::cover!(two && !resume && work == 1, "extra midnight debit");
        } else {
            let page = answer.unwrap();
            let hit = if resume { Instant(seed) } else { first };
            let more = (!resume || two).then_some(hit);
            assert!(page.items.0 == Some(hit) && page.items.1.is_none());
            assert!(page.more == more);
            kani::cover!(
                two && !resume && clock + d == 86400 && work == 1,
                "exact midnight cutoff"
            );
            kani::cover!(resume && two && work == 2, "second group lookahead");
            kani::cover!(resume && !two && work == 1, "last image");
        }
    }
    #[cfg(all(
        collector_page_model,
        not(any(collector_ranked_model, collector_explicit_model))
    ))]
    #[kani::proof]
    #[kani::unwind(4)]
    fn zoned_page_error() {
        use super::resolution::{Gap, Overlap};
        let at: i64 = kani::any();
        let width: i32 = kani::any();
        let fold: bool = kani::any();
        let resume: bool = kani::any();
        let items: usize = kani::any();
        let work: usize = kani::any();
        kani::assume((1..86400).contains(&width));
        kani::assume(3 * 86400 <= at && at < END - 86400);
        kani::assume((1..=65536).contains(&items));
        let (before, after) = if fold { (width, 0) } else { (0, width) };
        let changes = [super::zone::Transition {
            at: Instant(at),
            offset: after,
        }];
        let zone = Zone::new("test", "1", before, &changes).unwrap();
        let seed = at - 2 * 86400;
        let first = Instant(seed - i64::from(before));
        let schedule = Schedule {
            start: Some(seed),
            rule: Some(super::Rule {
                count: Some(3),
                until: None,
                ticks: [seed, at - 86400, at],
            }),
            basis: Basis::Floating,
            additions: std::vec::Vec::new(),
            exceptions: std::vec::Vec::new(),
        };
        let plan = Plan {
            schedule,
            zone: Some(zone),
            policy: Policy {
                gap: Gap::Error,
                overlap: Overlap::Error,
                ..PRE_TRANSITION
            },
            extra: BTreeSet::new(),
            removed: BTreeSet::new(),
        };
        let window = first..Instant(at + 86400);
        let limits = Limits { items, work };
        let result = if resume {
            plan.resume(window, first, limits)
        } else {
            plan.between(window, limits)
        };
        let early = !resume && items == 1;
        if work < if early { 2 } else { 3 } {
            assert!(matches!(result, Err(Error::BudgetExceeded)));
            kani::cover!(resume && work == 2, "short resume");
        } else if early {
            let page = result.unwrap();
            assert!(page.items.0 == Some(first) && page.items.1.is_none());
            assert!(page.more == Some(first));
            kani::cover!(work == 2 && width == 86399, "early cutoff");
        } else if fold {
            assert!(matches!(result, Err(Error::RepeatedTime)));
            kani::cover!(resume && items == 1 && work == 3, "resumed fold");
        } else {
            assert!(matches!(result, Err(Error::MissingTime)));
            kani::cover!(!resume && items == 65536 && work == 3, "wide gap page");
        }
    }
    #[cfg(all(collector_ranked_model, collector_page_model))]
    #[kani::proof]
    #[kani::unwind(3)]
    fn ranked_suffix_page() {
        let seed: i64 = kani::any();
        let last: i64 = kani::any();
        let add: i64 = kani::any();
        let hi: i64 = kani::any();
        let items: usize = kani::any();
        let work: usize = kani::any();
        let resume: bool = kani::any();
        kani::assume(0 <= seed && seed <= last && last < add && add < hi && hi < END);
        kani::assume((1..=65536).contains(&items));
        let s = Schedule {
            basis: Basis::Utc,
            start: Some(seed),
            rule: Some(super::Rule {
                freq: super::rule::Freq::Secondly,
                interval: 1,
                until: Some(super::rule::Until::Utc(Instant(last))),
                count: None,
            }),
            additions: std::vec![add],
            exceptions: std::vec::Vec::new(),
        };
        let mut extra = BTreeSet::new();
        extra.insert(add);
        let p = Plan {
            schedule: s,
            zone: None,
            policy: PRE_TRANSITION,
            extra,
            removed: BTreeSet::new(),
        };
        let limits = Limits { items, work };
        let window = Instant(last)..Instant(hi);
        let result = if resume {
            p.resume(window, Instant(last), limits)
        } else {
            p.between(window, limits)
        };
        let cost = if resume { 1 } else { 2 };
        if work < cost {
            assert!(matches!(result, Err(Error::BudgetExceeded)));
            kani::cover!(resume && work == 0, "unfunded suffix");
            kani::cover!(!resume && work == 1, "unfunded last");
            return;
        }
        let page = result.unwrap();
        let first = if resume { add } else { last };
        let second = (!resume && items > 1).then_some(Instant(add));
        let cursor = (!resume && items == 1).then_some(Instant(last));
        assert!(page.items.0 == Some(Instant(first)));
        assert!(page.items.1 == second);
        assert!(page.more == cursor);
        kani::cover!(
            last - seed > 2000000000 && page.more.is_some(),
            "distant cursor"
        );
        kani::cover!(resume && items == 65536 && work == 1, "explicit only");
        kani::cover!(last == seed && second.is_some(), "both dates");
        // Feed the actual cursor back into the same plan and window.
        // A failed attempt must leave the suffix available at a new size.
        if let Some(after) = page.more {
            let retry =
                |items, work| p.resume(Instant(last)..Instant(hi), after, Limits { items, work });
            assert!(matches!(retry(1, 0), Err(Error::BudgetExceeded)));
            let size: usize = kani::any();
            kani::assume((1..=65536).contains(&size));
            let suffix = retry(size, 1).unwrap();
            assert!(suffix.items.0 == Some(Instant(add)));
            assert!(suffix.items.1.is_none());
            assert!(suffix.more.is_none());
            kani::cover!(size == 65536 && add + 1 == END - 1, "last window retry");
            kani::cover!(size == 1 && add == last + 1, "adjacent suffix retry");
        }
    }

    // The cursor puts the first searched second inside the affected
    // interval. With minimum offset zero the exact seek key is local.
    #[cfg(collector_ranked_model)]
    #[kani::proof]
    #[kani::unwind(3)]
    fn collector_civil() {
        use super::resolution::{Gap, Overlap};
        let at: i64 = kani::any();
        let width: i32 = kani::any();
        let local: i64 = kani::any();
        let seed: i64 = kani::any();
        let included: bool = kani::any();
        let fold: bool = kani::any();
        let mode: u8 = kani::any();
        let work: usize = kani::any();
        let delta = i64::from(width);
        kani::assume((1..86400).contains(&width) && mode <= 4);
        kani::assume(delta <= seed && seed < at && at < END - 2 * delta);
        kani::assume(at <= local && local < at + delta);
        let (old, new) = if fold { (width, 0) } else { (0, width) };
        let changes = [super::zone::Transition {
            at: Instant(at),
            offset: new,
        }];
        let zone = Zone::new("test", "1", old, &changes).unwrap();
        let (gap, overlap) = match mode {
            0 => (Gap::Skip, Overlap::Skip),
            1 => (Gap::ShiftBackward, Overlap::Earlier),
            2 => (Gap::ShiftForward, Overlap::Later),
            3 => (Gap::Transition, Overlap::Both),
            _ => (Gap::Error, Overlap::Error),
        };
        let s = Schedule {
            basis: Basis::Floating,
            start: Some(seed),
            rule: Some(super::Rule {
                freq: super::rule::Freq::Secondly,
                interval: 1,
                until: Some(Until::Floating(if included { local } else { local - 1 })),
                count: None,
            }),
            additions: std::vec::Vec::new(),
            exceptions: std::vec::Vec::new(),
        };
        let extra = at + delta;
        let mut dates = BTreeSet::new();
        dates.insert(extra);
        let p = Plan {
            schedule: s,
            zone: Some(zone),
            policy: Policy {
                gap,
                overlap,
                ..PRE_TRANSITION
            },
            extra: dates,
            removed: BTreeSet::new(),
        };
        // The earlier image is always before the search window. The gap
        // boundary is visible only at its first missing second.
        let visible = mode == 2 || (mode == 3 && (fold || local == at));
        let expected = if work < 1 + usize::from(included) {
            Err(Error::BudgetExceeded)
        } else if included && mode == 4 {
            Err(if fold {
                Error::RepeatedTime
            } else {
                Error::MissingTime
            })
        } else if included && visible {
            Ok(Next::At(Instant(local)))
        } else {
            Ok(Next::At(Instant(extra)))
        };
        let next = p.next(Instant(local - 1), work);
        assert!(next == expected);
        kani::cover!(
            !included && mode == 4 && work == 1,
            "civil stop before rejection"
        );
        kani::cover!(
            included && mode == 4 && work == 1,
            "budget before rejection"
        );
        kani::cover!(matches!(next, Err(Error::RepeatedTime)), "civil fold error");
        kani::cover!(matches!(next, Err(Error::MissingTime)), "civil gap error");
        kani::cover!(
            included && fold && mode == 3 && work == 2,
            "civil later image"
        );
        kani::cover!(
            included && !fold && mode == 3 && local > at && work == 2,
            "boundary behind cursor"
        );
    }

    // Unit stride makes the oracle a discrete interval, with no division,
    // period loop or rank computation. A single hole costs at most one retry.
    #[cfg(collector_ranked_model)]
    #[kani::proof]
    #[kani::unwind(5)]
    fn collector_ranked() {
        let seed: i64 = kani::any();
        let after: i64 = kani::any();
        let hole: i64 = kani::any();
        let count: u32 = kani::any();
        let work: usize = kani::any();
        kani::assume((0..END).contains(&seed) && (0..END).contains(&after));
        kani::assume((-1..END).contains(&hole) && (1..=2147483647).contains(&count));
        let s = Schedule {
            basis: Basis::Utc,
            start: Some(seed),
            rule: Some(super::Rule {
                freq: super::rule::Freq::Secondly,
                interval: 1,
                until: None,
                count: Some(count),
            }),
            additions: std::vec::Vec::new(),
            exceptions: std::vec::Vec::new(),
        };
        let mut removed = BTreeSet::new();
        if hole >= 0 {
            removed.insert(hole);
        }
        let p = Plan {
            schedule: s,
            zone: None,
            policy: PRE_TRANSITION,
            extra: BTreeSet::new(),
            removed,
        };
        let end = END.min(seed + i64::from(count));
        let first = seed.max(after + 1);
        let eligible = first + i64::from(first == hole);
        let cost = usize::from(first < end) + usize::from(first == hole && eligible < end);
        let expected = if work < cost {
            Err(Error::BudgetExceeded)
        } else if eligible < end {
            Ok(Next::At(Instant(eligible)))
        } else {
            Ok(Next::Exhausted)
        };
        let answer = p.next(Instant(after), work);
        assert!(answer == expected);
        kani::cover!(after < seed && cost == 1 && work == 1, "before seed");
        kani::cover!(
            first - seed > 2000000000 && cost == 2 && work == 2,
            "distant retry"
        );
        kani::cover!(cost == 2 && work == 1, "retry underfunded");
        kani::cover!(
            first == hole && eligible == end && end < END && work == 1,
            "last counted excluded"
        );
        kani::cover!(
            first == hole && eligible == END && work == 1 && first < end,
            "last civil excluded"
        );
        kani::cover!(
            first - seed > 2147483647 && first < END && work == 0,
            "past count"
        );
    }
    #[cfg(not(any(collector_ranked_model, collector_explicit_model)))]
    #[kani::proof]
    #[kani::unwind(5)]
    fn collector_points() {
        let a: i64 = kani::any();
        let b: i64 = kani::any();
        let after: i64 = kani::any();
        kani::assume(0 <= a && a < b && b < END && 0 <= after && after < END);
        let count = if kani::any() { 1 } else { 2 };
        let s = Schedule {
            basis: Basis::Utc,
            start: Some(a),
            rule: Some(super::Rule {
                until: None,
                count: Some(count),
                ticks: [a, b, super::calendar::END],
            }),
            additions: std::vec::Vec::new(),
            exceptions: std::vec::Vec::new(),
        };
        // A compiled plan has already removed excluded explicit dates.
        let x: i64 = kani::any();
        let excluded: i64 = kani::any();
        kani::assume((-1..END).contains(&x) && (-1..END).contains(&excluded));
        let mut extra = BTreeSet::new();
        let mut removed = BTreeSet::new();
        if excluded >= 0 {
            removed.insert(excluded);
        }
        if x >= 0 && x != excluded {
            extra.insert(x);
        }
        let p = Plan {
            schedule: s,
            zone: None,
            policy: PRE_TRANSITION,
            extra,
            removed,
        };
        let work: usize = kani::any();

        let point: bool = kani::any();
        let lo = if point { after } else { after + 1 };
        let hi = if point { after + 1 } else { END };
        let visible = |t| lo <= t && t < hi && t != excluded;

        // Full set semantics independent of the streaming insertion order.
        let explicit = if visible(x) { x } else { hi };
        let first = if visible(a) { a } else { hi };
        let second = if count == 2 && visible(b) { b } else { hi };
        let best = first.min(second).min(explicit);
        // Periods strictly earlier than the best explicit date are
        // charged through the first eligible rule hit, including hidden
        // and excluded COUNT groups. The final cursor has an empty range.
        let visit_a = lo < hi && a < explicit;
        let visit_b = lo < hi && count == 2 && b < explicit && first == hi;
        let cost = usize::from(explicit < hi) + usize::from(visit_a) + usize::from(visit_b);
        let expected = if work < cost {
            Err(Error::BudgetExceeded)
        } else if best < hi {
            Ok(Next::At(Instant(best)))
        } else {
            Ok(Next::Exhausted)
        };
        if point {
            let membership = p.matches(Instant(after), work);
            assert!(membership == expected.map(|v| matches!(v, Next::At(_))));
            kani::cover!(
                after == b && excluded == a && visit_b && work >= cost,
                "match after exclusion"
            );
            kani::cover!(after == a && work == 0 && cost == 1, "match underfunded");
            return;
        }
        let answer = p.next(Instant(after), work);
        assert!(answer == expected);
        kani::cover!(
            after == a && count == 2 && work == 2 && best == b && visit_b,
            "second tick"
        );
        kani::cover!(
            x == a && after < a && x != excluded && work == 1,
            "duplicate cutoff"
        );
        kani::cover!(
            after < a && excluded == a && b < x && best == b && work == 3,
            "excluded then displaced"
        );
        kani::cover!(
            after == a && count == 1 && best == END && work == 1,
            "count before clipping"
        );
        kani::cover!(work == 2 && cost == 3, "one debit short");
    }

    // Two local candidates inside a backward transition. Their UTC
    // images interleave, so emitting both before considering the second
    // group can return the wrong successor.
    #[cfg(not(any(collector_ranked_model, collector_explicit_model)))]
    #[kani::proof]
    #[kani::unwind(5)]
    fn collector_fold() {
        let at: i64 = kani::any();
        let width: i32 = kani::any();
        let a: i64 = kani::any();
        let b: i64 = kani::any();
        let after: i64 = kani::any();
        kani::assume((2..86400).contains(&width));
        let delta = i64::from(width);
        kani::assume(delta <= at && at < END - delta);
        kani::assume(at <= a && a < b && b < at + delta);
        kani::assume((0..END).contains(&after));
        let changes = [super::zone::Transition {
            at: Instant(at),
            offset: 0,
        }];
        let zone = Zone::new("test", "1", width, &changes).unwrap();
        let count = if kani::any() { 1 } else { 2 };
        let s = Schedule {
            basis: Basis::Zoned(String::from("test")),
            start: Some(a),
            rule: Some(super::Rule {
                until: None,
                count: Some(count),
                ticks: [a, b, super::calendar::END],
            }),
            additions: std::vec::Vec::new(),
            exceptions: std::vec::Vec::new(),
        };
        let p = Plan {
            schedule: s,
            zone: Some(zone),
            policy: super::resolution::LITERAL_CLOCK,
            extra: BTreeSet::new(),
            removed: BTreeSet::new(),
        };
        let work: usize = kani::any();
        // Enumerate UTC segments in chronological order. Each local
        // group consumes exactly one slot, even with both images hidden.
        let cost = if after == END - 1 {
            0
        } else if count == 1 || after < a - delta {
            1
        } else {
            2
        };
        let expected = if work < cost {
            Err(Error::BudgetExceeded)
        } else if after < a - delta {
            Ok(Next::At(Instant(a - delta)))
        } else if count == 2 && after < b - delta {
            Ok(Next::At(Instant(b - delta)))
        } else if after < a {
            Ok(Next::At(Instant(a)))
        } else if count == 2 && after < b {
            Ok(Next::At(Instant(b)))
        } else {
            Ok(Next::Exhausted)
        };
        let successor = p.next(Instant(after), work);
        assert!(successor == expected);
        kani::cover!(
            count == 2 && after == a - delta && work == 2,
            "interleaved replacement"
        );
        kani::cover!(
            count == 1 && after == a - delta && work == 1,
            "one group both hits"
        );
        kani::cover!(count == 2 && after == a && work == 2, "later fold image");
        kani::cover!(count == 2 && after == b && work == 1, "hidden groups debit");
    }

    // One valid start, one nonexistent label, one valid successor.
    // COUNT=2. Only Skip should reach the third period.
    #[cfg(not(any(collector_ranked_model, collector_explicit_model)))]
    #[kani::proof]
    #[kani::unwind(5)]
    fn collector_gap() {
        use super::resolution::{Gap, Overlap};
        let at: i64 = kani::any();
        let width: i32 = kani::any();
        let a: i64 = kani::any();
        let missing: i64 = kani::any();
        let b: i64 = kani::any();
        let after: i64 = kani::any();
        kani::assume((1..86400).contains(&width));
        let delta = i64::from(width);
        kani::assume(delta <= at && at < END - delta);
        kani::assume(0 <= a && a < at && at <= missing && missing < at + delta);
        kani::assume(at + delta <= b && b < END && (0..END).contains(&after));
        let changes = [super::zone::Transition {
            at: Instant(at),
            offset: width,
        }];
        let zone = Zone::new("test", "1", 0, &changes).unwrap();
        let gap = match kani::any::<u8>() {
            0 => Gap::Skip,
            1 => Gap::ShiftForward,
            2 => Gap::ShiftBackward,
            3 => Gap::Transition,
            _ => Gap::Error,
        };
        let s = Schedule {
            basis: Basis::Zoned(String::from("test")),
            start: Some(a),
            rule: Some(super::Rule {
                until: None,
                count: Some(2),
                ticks: [a, missing, b],
            }),
            additions: std::vec::Vec::new(),
            exceptions: std::vec::Vec::new(),
        };
        let p = Plan {
            schedule: s,
            zone: Some(zone),
            policy: Policy {
                gap,
                overlap: Overlap::Both,
                ..PRE_TRANSITION
            },
            extra: BTreeSet::new(),
            removed: BTreeSet::new(),
        };
        let work: usize = kani::any();
        let empty = after == END - 1;
        let hidden = after < a && a <= missing - delta;
        let cost = if empty {
            0
        } else if hidden {
            1
        } else if gap == Gap::Skip && after >= a {
            3
        } else {
            2
        };
        let expected = if work < cost {
            Err(Error::BudgetExceeded)
        } else if empty {
            Ok(Next::Exhausted)
        } else if hidden {
            Ok(Next::At(Instant(a)))
        } else if gap == Gap::Error {
            Err(Error::MissingTime)
        } else {
            let second = match gap {
                Gap::Skip => b - delta,
                Gap::ShiftForward => missing,
                Gap::ShiftBackward => missing - delta,
                Gap::Transition => at,
                Gap::Error => unreachable!(),
            };
            let best = if after < a && (second <= after || a <= second) {
                Some(a)
            } else if after < second {
                Some(second)
            } else {
                None
            };
            Ok(best.map_or(Next::Exhausted, |t| Next::At(Instant(t))))
        };
        let actual = p.next(Instant(after), work);
        assert!(actual == expected);
        kani::cover!(
            gap == Gap::Skip && after == a && work == 3,
            "skip preserves quota"
        );
        kani::cover!(
            gap == Gap::Error && after < a && a == missing - delta && work == 1,
            "gap hidden at equality"
        );
        kani::cover!(
            gap == Gap::Error && after == a && work == 1,
            "budget before missing time"
        );
        kani::cover!(
            gap == Gap::Error && after == a && work == 2,
            "funded missing time"
        );
        kani::cover!(
            gap == Gap::ShiftBackward
                && after < missing - delta
                && missing - delta < a
                && work == 2,
            "backward displacement"
        );
        kani::cover!(
            gap == Gap::ShiftForward && after == a && work == 2,
            "shift to later instant"
        );
        kani::cover!(
            gap == Gap::Transition && after == a && work == 2,
            "snap to transition"
        );
    }

    // One repeated local label. UTC UNTIL can split its images.
    // A later RDATE survives even when the rule window is empty.
    #[cfg(not(any(collector_ranked_model, collector_explicit_model)))]
    #[kani::proof]
    #[kani::unwind(5)]
    fn collector_until() {
        let at: i64 = kani::any();
        let width: i32 = kani::any();
        let a: i64 = kani::any();
        let until: i64 = kani::any();
        let extra: i64 = kani::any();
        let after: i64 = kani::any();
        kani::assume((1..86400).contains(&width));
        let delta = i64::from(width);
        kani::assume(delta <= at && at < END - delta);
        kani::assume(at <= a && a < at + delta);
        let early = a - delta;
        kani::assume(early <= until && until < extra && extra < END && extra >= at + delta);
        kani::assume((0..END).contains(&after));
        let changes = [super::zone::Transition {
            at: Instant(at),
            offset: 0,
        }];
        let zone = Zone::new("test", "1", width, &changes).unwrap();
        let s = Schedule {
            basis: Basis::Zoned(String::from("test")),
            start: Some(a),
            rule: Some(super::Rule {
                until: Some(Until::Utc(Instant(until))),
                count: None,
                ticks: [a, END, END],
            }),
            additions: std::vec::Vec::new(),
            exceptions: std::vec::Vec::new(),
        };
        let mut dates = BTreeSet::new();
        dates.insert(extra);
        let p = Plan {
            schedule: s,
            zone: Some(zone),
            policy: super::resolution::LITERAL_CLOCK,
            extra: dates,
            removed: BTreeSet::new(),
        };
        let work: usize = kani::any();
        // The supplied grid always seeks to its first period. Its earliest
        // image is within UNTIL, so a nonempty rule window costs one visit.
        let cost = usize::from(after < extra) + usize::from(after < until);
        let expected = if work < cost {
            Err(Error::BudgetExceeded)
        } else if after < early {
            Ok(Next::At(Instant(early)))
        } else if after < a && a <= until {
            Ok(Next::At(Instant(a)))
        } else if after < extra {
            Ok(Next::At(Instant(extra)))
        } else {
            Ok(Next::Exhausted)
        };
        let next = p.next(Instant(after), work);
        assert!(next == expected);
        kani::cover!(
            after < early && until == early && work == 2,
            "first image inclusive"
        );
        kani::cover!(
            after == early && until == a && work == 2,
            "second image inclusive"
        );
        kani::cover!(
            after == early && early < until && until < a && work == 2,
            "split pair retains addition"
        );
        kani::cover!(after == until && work == 1, "only explicit debit");
        kani::cover!(after == extra && work == 0, "past explicit date");
        kani::cover!(after < until && work == 1, "rule debit required");
    }

    #[cfg(collector_page_model)]
    #[cfg(not(any(collector_ranked_model, collector_explicit_model)))]
    #[kani::proof]
    #[kani::unwind(5)]
    fn collector_page() {
        let at: i64 = kani::any();
        let width: i32 = kani::any();
        let a: i64 = kani::any();
        let start: i64 = kani::any();
        let end: i64 = kani::any();
        let cursor: i64 = kani::any();
        kani::assume((1..86400).contains(&width));
        let delta = i64::from(width);
        kani::assume(delta <= at && at < END - delta);
        kani::assume(at <= a && a < at + delta);
        kani::assume(0 <= start && start <= end && end < END);
        let resume: bool = kani::any();
        kani::assume(!resume || (start <= cursor && cursor < end));
        let changes = [super::zone::Transition {
            at: Instant(at),
            offset: 0,
        }];
        let zone = Zone::new("test", "1", width, &changes).unwrap();
        let s = Schedule {
            basis: Basis::Zoned(String::from("test")),
            start: Some(a),
            rule: Some(super::Rule {
                until: None,
                count: Some(1),
                ticks: [a, END, END],
            }),
            additions: std::vec::Vec::new(),
            exceptions: std::vec::Vec::new(),
        };
        let p = Plan {
            schedule: s,
            zone: Some(zone),
            policy: super::resolution::LITERAL_CLOCK,
            extra: BTreeSet::new(),
            removed: BTreeSet::new(),
        };
        let limits = Limits {
            items: kani::any(),
            work: kani::any(),
        };
        kani::assume((1..=65536).contains(&limits.items));
        let window = Instant(start)..Instant(end);
        let result = if resume {
            p.resume(window, Instant(cursor), limits)
        } else {
            p.between(window, limits)
        };
        // Filter the full inverse image independently of query bounds
        // passed to the collector, then project the requested prefix.
        let visible = |t| start <= t && t < end && (!resume || cursor < t);
        let early = visible(a - delta).then_some(Instant(a - delta));
        let late = visible(a).then_some(Instant(a));
        let first = early.or(late);
        let second = early.and(late);
        let empty_window = start == end || (resume && cursor == end - 1);
        if !empty_window && a - delta < end && limits.work == 0 {
            assert!(result == Err(Error::BudgetExceeded));
            kani::cover!(early.is_some() && late.is_some(), "unfunded pair");
            return;
        }
        let page = result.unwrap();
        assert!(page.items.0 == first);
        assert!(page.items.1 == if limits.items == 1 { None } else { second });
        assert!(
            page.more
                == if limits.items == 1 && second.is_some() {
                    first
                } else {
                    None
                }
        );
        kani::cover!(!resume && page.more.is_some(), "trim pair");
        kani::cover!(
            resume && cursor == a - delta && first == Some(Instant(a)),
            "resume between images"
        );
        kani::cover!(resume && page.more.is_some(), "resumed lookahead");
        kani::cover!(limits.items == 2 && second.is_some(), "full final page");
        kani::cover!(end == a && early.is_some(), "exclusive late image");
        kani::cover!(
            resume && empty_window && limits.work == 0,
            "empty resumed window"
        );
    }
    #[cfg(collector_explicit_model)]
    #[kani::proof]
    #[kani::unwind(5)]
    fn compile_explicit() {
        let seed: i64 = kani::any();
        let add: i64 = kani::any();
        let remove: i64 = kani::any();
        let after: i64 = kani::any();
        let work: usize = kani::any();
        kani::assume((0..END).contains(&seed) && (0..END).contains(&add));
        kani::assume((0..END).contains(&remove) && (0..END).contains(&after));
        let s = Schedule {
            start: Some(seed),
            additions: [add],
            exceptions: [remove],
            basis: Basis::Utc,
            rule: None,
        };
        let plan: Plan = s.plan().unwrap();
        let lo = seed.min(add);
        let hi = seed.max(add);
        let eligible = |t| t > after && t != remove;
        let expected = if lo == remove && hi == remove {
            Ok(Next::KnownEmpty)
        } else if !eligible(lo) && !eligible(hi) {
            Ok(Next::Exhausted)
        } else if work == 0 {
            Err(Error::BudgetExceeded)
        } else {
            Ok(Next::At(Instant(if eligible(lo) { lo } else { hi })))
        };
        let answer = plan.next(Instant(after), work);
        assert!(answer == expected);
        kani::cover!(lo == remove && hi == remove && work == 0, "fully cancelled");
        kani::cover!(
            lo == remove && hi > after && hi != remove && work == 1,
            "surviving maximum"
        );
        kani::cover!(
            after < add && add < seed && seed != remove && add != remove && work == 1,
            "addition wins"
        );
        kani::cover!(after == hi && hi != remove && work == 0, "empty suffix");
        kani::cover!(
            seed == add && seed != remove && seed > after && work == 0,
            "duplicate unfunded"
        );
    }
    /// Exercise retry and continuation through the public API over arbitrary
    /// distinct explicit UTC ticks. The two-entry model fits the entire input.
    #[cfg(all(collector_page_model, collector_explicit_model))]
    #[kani::proof]
    #[kani::unwind(4)]
    fn explicit_retry_pages() {
        let a: i64 = kani::any();
        let b: i64 = kani::any();
        kani::assume(0 <= a && a < b && b < END - 1);
        let schedule = Schedule {
            start: Some(a),
            additions: [b],
            exceptions: [b + 1],
            basis: Basis::Utc,
            rule: None,
        };
        let plan: Plan = schedule.plan().unwrap();
        let window = Instant(a)..Instant(b + 1);
        let items: usize = kani::any();
        kani::assume((1..=65536).contains(&items));
        let short = plan.between(window.clone(), Limits { items, work: 1 });
        assert!(matches!(short, Err(Error::BudgetExceeded)));
        let first = plan
            .between(window.clone(), Limits { items: 1, work: 2 })
            .unwrap();
        assert!(first.items.0 == Some(Instant(a)) && first.items.1.is_none());
        let cursor = first.more.unwrap();
        assert!(cursor == Instant(a));
        let retry = plan.resume(window.clone(), cursor, Limits { items: 1, work: 0 });
        assert!(matches!(retry, Err(Error::BudgetExceeded)));
        let last = plan
            .resume(window, cursor, Limits { items, work: 1 })
            .unwrap();
        assert!(last.items.0 == Some(Instant(b)) && last.items.1.is_none());
        assert!(last.more.is_none());
        kani::cover!(items == 65536 && a == 0 && b == END - 2, "wide retry");
        kani::cover!(items == 1 && b == a + 1, "adjacent retry");
    }

    #[cfg(collector_explicit_model)]
    #[kani::proof]
    #[kani::unwind(5)]
    fn compile_fold() {
        let at: i64 = kani::any();
        let width: i32 = kani::any();
        let label: i64 = kani::any();
        let excluded: i64 = kani::any();
        let after: i64 = kani::any();
        let work: usize = kani::any();
        kani::assume((1..86400).contains(&width));
        let delta = i64::from(width);
        kani::assume(delta <= at && at < END - delta);
        kani::assume((at..at + delta).contains(&label));
        kani::assume((at..at + delta).contains(&excluded));
        kani::assume((0..END).contains(&after));
        let changes = [super::zone::Transition {
            at: Instant(at),
            offset: 0,
        }];
        let zone = Zone::new("test", "1", width, &changes).unwrap();
        let s = Schedule {
            start: Some(label),
            additions: [label],
            exceptions: [excluded],
            basis: Basis::Zoned(String::from("test")),
            rule: None,
        };
        let plan: Plan = s
            .plan_in(zone, super::resolution::LITERAL_CLOCK)
            .unwrap();
        let expected = if excluded == label {
            Ok(Next::KnownEmpty)
        } else if after >= label {
            Ok(Next::Exhausted)
        } else if work == 0 {
            Err(Error::BudgetExceeded)
        } else if after < label - delta {
            Ok(Next::At(Instant(label - delta)))
        } else {
            Ok(Next::At(Instant(label)))
        };
        let answer = plan.next(Instant(after), work);
        assert!(answer == expected);
        kani::cover!(
            excluded == label && work == 0 && after < label - delta,
            "both cancelled"
        );
        kani::cover!(
            excluded != label && work == 1 && after < label - delta,
            "first image"
        );
        kani::cover!(
            excluded != label && work == 1 && after == label - delta,
            "strict second image"
        );
        kani::cover!(
            excluded != label && work == 0 && after == label,
            "past both"
        );
        kani::cover!(
            excluded != label && work == 0 && after == label - delta,
            "later unfunded"
        );
    }
}
