use core::ops::Range;
// Two values suffice for a cap of one, including transient overflow.
// Explicit assertion guards against widening the harness silently.
//
// The entries are integers and a length, not options. An option lends its
// spare values to an enum around the set, as `Retained` is. The variant would
// then be read from a word that also says whether the set has an entry. Kani
// would not know it and would check every variant in each harness.
#[derive(Clone, Debug, Default)]
pub struct BTreeSet<T> {
    least: T,
    greatest: T,
    len: usize,
}
impl PartialEq for BTreeSet<i64> {
    fn eq(&self, other: &Self) -> bool {
        self.first() == other.first() && self.second() == other.second()
    }
}
impl Eq for BTreeSet<i64> {}
impl BTreeSet<i64> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn range(&self, r: Range<i64>) -> impl Iterator<Item = &i64> {
        self.iter().filter(move |t| r.contains(t))
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &i64> {
        self.first().into_iter().chain(self.second())
    }
    pub fn first(&self) -> Option<&i64> {
        (self.len > 0).then_some(&self.least)
    }
    fn second(&self) -> Option<&i64> {
        (self.len > 1).then_some(&self.greatest)
    }
    pub fn last(&self) -> Option<&i64> {
        self.second().or(self.first())
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn contains(&self, t: &i64) -> bool {
        self.first() == Some(t) || self.second() == Some(t)
    }
    pub fn insert(&mut self, t: i64) {
        if self.contains(&t) {
            return;
        }
        assert!(self.len < 2);
        if self.len == 0 {
            self.least = t;
        } else {
            self.greatest = t.max(self.least);
            self.least = t.min(self.least);
        }
        self.len += 1;
    }
    pub fn pop_last(&mut self) -> Option<i64> {
        let last = self.last().copied()?;
        self.len -= 1;
        Some(last)
    }
    pub fn retain(&mut self, mut keep: impl FnMut(&i64) -> bool) {
        let least = self.first().is_some_and(&mut keep);
        let greatest = self.second().is_some_and(keep);
        if greatest && !least {
            self.least = self.greatest;
        }
        self.len = usize::from(least) + usize::from(greatest);
    }
    pub fn into_iter(self) -> impl Iterator<Item = i64> {
        let first = self.first().copied();
        let second = self.second().copied();
        first.into_iter().chain(second)
    }
}
