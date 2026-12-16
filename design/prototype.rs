//! Executable API sketch for finite, already resolved occurrences.
use std::{collections::BTreeSet, num::NonZeroUsize, ops::Range};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Instant(i64, u32);

impl Instant {
    pub fn new(seconds: i64, nanos: u32) -> Result<Self, Error> {
        if nanos >= 1_000_000_000 {
            return Err(Error::OutOfRange);
        }
        Ok(Self(seconds, nanos))
    }
    pub fn parts(self) -> (i64, u32) {
        (self.0, self.1)
    }
}

#[derive(Debug, PartialEq)]
pub enum Error {
    OutOfRange,
    ReversedBounds,
    BudgetExceeded,
}
#[derive(Debug, PartialEq)]
pub enum Next {
    At(Instant),
    KnownEmpty,
    Exhausted,
}
#[derive(Debug, PartialEq)]
pub enum End {
    Complete,
    More(Instant),
}
#[derive(Debug, PartialEq)]
pub struct Page {
    pub items: Vec<Instant>,
    pub end: End,
}
pub struct Limits {
    pub items: NonZeroUsize,
    pub work: usize,
}

pub struct Plan(BTreeSet<Instant>);
impl Plan {
    pub fn explicit(include: &[Instant], exclude: &[Instant]) -> Self {
        let mut set: BTreeSet<_> = include.iter().copied().collect();
        for t in exclude {
            set.remove(t);
        }
        Self(set)
    }

    pub fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        use std::ops::Bound::*;
        if self.0.is_empty() {
            return Ok(Next::KnownEmpty);
        }
        match self.0.range((Excluded(after), Unbounded)).next() {
            None => Ok(Next::Exhausted),
            Some(_) if work == 0 => Err(Error::BudgetExceeded),
            Some(&t) => Ok(Next::At(t)),
        }
    }

    pub fn matches(&self, at: Instant, work: usize) -> Result<bool, Error> {
        if work == 0 {
            return Err(Error::BudgetExceeded);
        }
        Ok(self.0.contains(&at))
    }

    pub fn between(&self, window: Range<Instant>, limits: Limits) -> Result<Page, Error> {
        self.page(window, None, limits)
    }

    pub fn resume(
        &self,
        window: Range<Instant>,
        last: Instant,
        limits: Limits,
    ) -> Result<Page, Error> {
        self.page(window, Some(last), limits)
    }

    fn page(
        &self,
        window: Range<Instant>,
        last: Option<Instant>,
        limits: Limits,
    ) -> Result<Page, Error> {
        use std::ops::Bound::*;
        if window.start > window.end {
            return Err(Error::ReversedBounds);
        }
        let lower = match last {
            Some(t) if window.contains(&t) => Excluded(t),
            Some(_) => return Err(Error::OutOfRange),
            None => Included(window.start),
        };
        let mut items = Vec::new();
        for (cost, &t) in self.0.range((lower, Excluded(window.end))).enumerate() {
            if cost >= limits.work {
                return Err(Error::BudgetExceeded);
            }
            if items.len() == limits.items.get() {
                let last = items[items.len() - 1];
                return Ok(Page {
                    items,
                    end: End::More(last),
                });
            }
            items.push(t);
        }
        Ok(Page {
            items,
            end: End::Complete,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(n: i64) -> Instant {
        Instant::new(n, 0).unwrap()
    }
    fn one(work: usize) -> Limits {
        Limits {
            items: NonZeroUsize::MIN,
            work,
        }
    }
    #[test]
    fn outcomes() {
        let p = Plan::explicit(&[t(5), t(1), t(3), t(3), t(4)], &[t(3)]);
        assert_eq!(p.next(t(1), 1), Ok(Next::At(t(4))));
        assert_eq!(p.next(t(1), 0), Err(Error::BudgetExceeded));
        assert_eq!(p.matches(t(3), 1), Ok(false));
        assert_eq!(p.next(t(5), 1), Ok(Next::Exhausted));
        assert_eq!(
            Plan::explicit(&[t(1)], &[t(1)]).next(t(0), 1),
            Ok(Next::KnownEmpty)
        );
        assert_eq!(p.between(t(1)..t(5), one(1)), Err(Error::BudgetExceeded));
        assert_eq!(
            p.between(t(1)..t(5), one(2)),
            Ok(Page {
                items: vec![t(1)],
                end: End::More(t(1))
            })
        );
        assert_eq!(
            p.resume(t(1)..t(5), t(1), one(1)),
            Ok(Page {
                items: vec![t(4)],
                end: End::Complete
            })
        );
        assert_eq!(p.between(t(1)..t(1), one(0)).unwrap().items, vec![]);
        assert_eq!(p.between(t(2)..t(1), one(1)), Err(Error::ReversedBounds));
    }
    #[test]
    fn boundaries() {
        let max = Instant::new(i64::MAX, 999_999_999).unwrap();
        let p = Plan::explicit(&[t(i64::MIN), max], &[]);
        assert_eq!(p.matches(t(i64::MIN), 1), Ok(true));
        assert_eq!(p.next(max, 1), Ok(Next::Exhausted));
        assert_eq!(Instant::new(0, 1_000_000_000), Err(Error::OutOfRange));
    }

    #[test]
    fn compare_small_sets_with_predicate_model() {
        let subset = |mask: u32| {
            (0..5)
                .filter(|i| mask & (1 << i) != 0)
                .map(t)
                .collect::<Vec<_>>()
        };
        for included in 0..32 {
            for excluded in 0..32 {
                let plan = Plan::explicit(&subset(included), &subset(excluded));
                let model = subset(included & !excluded);
                for n in -1..=5 {
                    let a = t(n);
                    assert_eq!(plan.matches(a, 1), Ok(model.contains(&a)));
                    let expected = match model.iter().find(|&&x| x > a) {
                        Some(&x) => Next::At(x),
                        None if model.is_empty() => Next::KnownEmpty,
                        None => Next::Exhausted,
                    };
                    assert_eq!(plan.next(a, 1), Ok(expected));
                    for end in n..=5 {
                        let window = a..t(end);
                        let mut page = plan.between(window.clone(), one(2)).unwrap();
                        let mut got = page.items;
                        while let End::More(last) = page.end {
                            assert_eq!(got.last(), Some(&last));
                            assert!(got.len() < model.len());
                            page = plan.resume(window.clone(), last, one(2)).unwrap();
                            got.extend(page.items);
                        }
                        assert_eq!(
                            got,
                            model
                                .iter()
                                .copied()
                                .filter(|x| window.contains(x))
                                .collect::<Vec<_>>()
                        );
                    }
                }
            }
        }
    }
}
