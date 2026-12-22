//! Independent UTC segment inversion for small synthetic transition tables.
//! Inputs are whole seconds near the Unix epoch with separated transitions.
#[derive(Clone, Copy, Debug)]
pub enum Gap {
    Skip,
    Forward,
    Backward,
    Boundary,
    Reject,
}
#[derive(Clone, Copy, Debug)]
pub enum Fold {
    Earlier,
    Later,
    Both,
    Skip,
    Reject,
}
#[derive(Clone, Copy, Debug)]
pub enum Bound {
    Count(usize),
    Utc(i64),
    Civil(i64),
}
#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    Missing,
    Repeated,
    Incomplete,
}

pub struct Clock {
    pub initial: i64,
    pub changes: Vec<(i64, i64)>,
    pub gap: Gap,
    pub fold: Fold,
}

impl Clock {
    pub fn resolve(&self, local: i64) -> Result<Vec<i64>, Problem> {
        let mut from = i64::MIN;
        let mut offset = self.initial;
        let mut hits = Vec::new();
        let mut hole = None;
        for &(until, next) in &self.changes {
            let utc = local - offset;
            if (from..until).contains(&utc) {
                hits.push(utc);
            }
            if (until + offset..until + next).contains(&local) {
                hole = Some((until, offset, next));
            }
            from = until;
            offset = next;
        }
        if local - offset >= from {
            hits.push(local - offset);
        }
        match hits.as_slice() {
            [] => {
                let (transition, old, new) = hole.expect("no inverse outside a gap");
                let width = new - old;
                match self.gap {
                    Gap::Skip => Ok(vec![]),
                    Gap::Forward => Ok(vec![local + width - new]),
                    Gap::Backward => Ok(vec![local - width - old]),
                    Gap::Boundary => Ok(vec![transition]),
                    Gap::Reject => Err(Problem::Missing),
                }
            }
            [_] => Ok(hits),
            [a, b] => match self.fold {
                Fold::Earlier => Ok(vec![*a]),
                Fold::Later => Ok(vec![*b]),
                Fold::Both => Ok(hits),
                Fold::Skip => Ok(vec![]),
                Fold::Reject => Err(Problem::Repeated),
            },
            _ => panic!("reference requires isolated transitions"),
        }
    }

    pub fn reading(&self, utc: i64) -> i64 {
        let change = self.changes.iter().rev().find(|&&(at, _)| at <= utc);
        utc + change.map_or(self.initial, |&(_, offset)| offset)
    }

    /// Walk real time from a resolved start through an inclusive instant,
    /// reading the clock at every step. COUNT is spent on selected instants.
    pub fn elapsed(
        &self,
        start: i64,
        step: i64,
        through: i64,
        count: Option<usize>,
        admits: impl Fn(i64) -> bool,
    ) -> Vec<i64> {
        let mut result = Vec::new();
        let mut t = start;
        while t <= through && count != Some(result.len()) {
            if admits(self.reading(t)) {
                result.push(t);
            }
            t += step;
        }
        result
    }

    /// The caller enumerates through the civil bound or the UTC bound
    /// plus the largest offset. COUNT requires enough nonempty groups.
    pub fn expand(
        &self,
        times: &[i64],
        bound: Bound,
        additions: &[i64],
        exclusions: &[i64],
    ) -> Result<Vec<i64>, Problem> {
        let mut removed = Vec::new();
        let mut result = Vec::new();
        for &x in exclusions {
            removed.extend(self.resolve(x)?);
        }
        for &x in additions {
            result.extend(self.resolve(x)?);
        }
        let mut used = 0;
        for &x in times {
            if matches!(bound,Bound::Count(n) if used==n) || matches!(bound,Bound::Civil(u) if x>u)
            {
                break;
            }
            let hits = self.resolve(x)?;
            if !hits.is_empty() {
                used += 1;
            }
            result.extend(
                hits.into_iter()
                    .filter(|&t| !matches!(bound,Bound::Utc(u) if t>u)),
            );
        }
        if matches!(bound,Bound::Count(n) if used<n) {
            return Err(Problem::Incomplete);
        }
        result.retain(|x| !removed.contains(x));
        result.sort_unstable();
        result.dedup();
        Ok(result)
    }

    /// Model of a paging restart. `periods` holds the labels of each nominal
    /// period from the first. Entry i is the COUNT used before period i, for
    /// each i from which a scan still finds every instant after `last`. That
    /// holds exactly while no label of an earlier period has a later image.
    /// A rank within a period is deliberately absent. A later label can have
    /// an earlier image, and one label can have two images or none.
    #[allow(dead_code)]
    pub fn restarts(
        &self,
        periods: &[Vec<i64>],
        count: usize,
        last: i64,
    ) -> Result<Vec<usize>, Problem> {
        let mut used = 0;
        let mut result = vec![0];
        for labels in periods {
            for &x in labels {
                if used == count {
                    break;
                }
                let hits = self.resolve(x)?;
                if hits.iter().any(|&t| t > last) {
                    return Ok(result);
                }
                used += usize::from(!hits.is_empty());
            }
            result.push(used);
        }
        Ok(result)
    }
}
