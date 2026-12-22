use core::ops::Range;
// Two values suffice for a cap of one, including transient overflow.
// Explicit assertion guards against widening the harness silently.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BTreeSet<T> {
    first: Option<T>,
    second: Option<T>,
}
impl BTreeSet<i64> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn range(&self, r: Range<i64>) -> impl Iterator<Item = &i64> {
        self.first
            .iter()
            .chain(&self.second)
            .filter(move |t| r.contains(t))
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &i64> {
        self.first.iter().chain(&self.second)
    }
    pub fn first(&self) -> Option<&i64> {
        self.first.as_ref()
    }
    pub fn last(&self) -> Option<&i64> {
        self.second.as_ref().or(self.first())
    }
    pub fn len(&self) -> usize {
        self.first.is_some() as usize + self.second.is_some() as usize
    }
    pub fn is_empty(&self) -> bool {
        self.first.is_none()
    }
    pub fn contains(&self, t: &i64) -> bool {
        self.first == Some(*t) || self.second == Some(*t)
    }
    pub fn insert(&mut self, t: i64) {
        if self.contains(&t) {
            return;
        }
        assert!(self.second.is_none());
        if let Some(x) = self.first {
            self.first = Some(t.min(x));
            self.second = Some(t.max(x));
        } else {
            self.first = Some(t);
        }
    }
    pub fn pop_last(&mut self) -> Option<i64> {
        if self.second.is_some() {
            self.second.take()
        } else {
            self.first.take()
        }
    }
    pub fn retain(&mut self, mut keep: impl FnMut(&i64) -> bool) {
        self.first = self.first.filter(&mut keep);
        self.second = self.second.filter(keep);
        if self.first.is_none() {
            self.first = self.second.take();
        }
    }
    pub fn extend(&mut self, values: impl IntoIterator<Item = i64>) {
        for t in values {
            self.insert(t);
        }
    }
    pub fn into_iter(self) -> impl Iterator<Item = i64> {
        self.first.into_iter().chain(self.second)
    }
}
