//! Constant-time successor on a plain fixed grid across one isolated
//! offset change. The [model](../../formal/TransitionSeek.lean) proves
//! the branch minimum, the first relevant policy error and the debit.
//!
//! Local labels below `at + min(before, after)` have the unique image
//! `label - before`. Labels at or above `at + max(before, after)` have the
//! unique image `label - after`. Labels between them fall in a gap when
//! the offset rises and in an overlap when it falls. Within each of these
//! three runs every resolved image is the label minus a constant, or the
//! transition instant itself, so its least image at or after the cursor
//! comes from a single first-index computation.
use super::{
    calendar::{DAY, END},
    period::first_index,
    resolution::{Gap, Overlap, Policy},
    Error,
};

/// The offset `before` applies strictly before `at`, `after` from `at`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shift {
    pub at: i64,
    pub before: i64,
    pub after: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Reply {
    At(i64),
    Exhausted,
    Fail(Error),
}

/// Ticks `seed + i * stride` on periods `base + i * stride`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lattice {
    pub base: i64,
    pub seed: i64,
    pub stride: i64,
}

/// Every label resolves to at least one image and consumes one COUNT slot.
pub(super) fn consumes_every_label(policy: Policy) -> bool {
    !matches!(policy.gap, Gap::Skip | Gap::Error)
        && !matches!(policy.overlap, Overlap::Skip | Overlap::Error)
}

impl Lattice {
    fn tick(self, i: i64) -> i64 {
        self.seed + i * self.stride
    }
    /// First index whose tick is at or after `x`.
    fn index(self, x: i64) -> i64 {
        first_index(self.seed, x, self.stride)
    }
    /// Least `tick(i) - c` at or after `lo` over `from <= i < to`.
    fn least(self, from: i64, to: i64, c: i64, lo: i64) -> Option<i64> {
        let j = from.max(self.index(lo + c));
        (j < to).then(|| self.tick(j) - c)
    }

    /// The reply of the generic collector for a strict successor at `lo`
    /// with an IANA zone (search envelope of one day on both sides), an
    /// unbounded plain rule without explicit dates, and the given change
    /// as the only one in (lo-3d, lo+5d]. `quota` is the rule COUNT.
    /// Returns the reply and the work units spent before it, or None
    /// where the premises of the model do not hold.
    pub(super) fn successor(
        self,
        lo: i64,
        shift: Shift,
        policy: Policy,
        quota: Option<i64>,
    ) -> Option<(Reply, usize)> {
        let Self { base, seed, stride } = self;
        if !(0 < stride && stride <= DAY && base <= seed && seed < base + stride)
            || seed > lo - DAY
            || !(4 * DAY..END - 5 * DAY).contains(&lo)
            || ![shift.before, shift.after]
                .iter()
                .all(|o| (-DAY + 1..DAY).contains(o))
        {
            return None;
        }
        if quota.is_some() && (seed < DAY || !consumes_every_label(policy)) {
            return None;
        }
        // The generic loop seeks the period holding lo - 1d. COUNT
        // starts from the seed instead, since every label consumes.
        let first = (lo - DAY - base) / stride;
        let cap = quota.unwrap_or(i64::MAX);
        let Shift { at, before, after } = shift;
        let (low, high) = (before.min(after), before.max(after));
        let middle = self.index(at + low).max(first);
        let late = self.index(at + high).max(first);
        let early = self.least(first, middle.min(cap), before, lo);
        let run = |c| self.least(middle, late.min(cap), c, lo);
        let mut fault = None;
        let images = match (after.cmp(&before), policy.gap, policy.overlap) {
            (core::cmp::Ordering::Equal, _, _) => [None, None],
            (core::cmp::Ordering::Greater, gap, _) => match gap {
                Gap::Skip => [None, None],
                Gap::ShiftForward => [run(before), None],
                Gap::ShiftBackward => [run(after), None],
                Gap::Transition => [(middle < late.min(cap) && at >= lo).then_some(at), None],
                Gap::Error => {
                    fault = Some(Error::MissingTime);
                    [None, None]
                }
            },
            (core::cmp::Ordering::Less, _, overlap) => match overlap {
                Overlap::Earlier => [run(before), None],
                Overlap::Later => [run(after), None],
                Overlap::Both => [run(before), run(after)],
                Overlap::Skip => [None, None],
                Overlap::Error => {
                    fault = Some(Error::RepeatedTime);
                    [None, None]
                }
            },
        };
        if let Some(e) = fault {
            // Without COUNT. Earlier run labels were not relevant, so the
            // cutoff when the first relevant one is visited comes from the
            // run before the change alone.
            let upper = early.unwrap_or(END);
            let j = middle.max(self.index(lo + low));
            if j < late && self.tick(j) - high < upper {
                return Some((Reply::Fail(e), usize::try_from(j - first + 1).ok()?));
            }
        }
        let hit = [
            early,
            images[0],
            images[1],
            self.least(late, cap, after, lo),
        ]
        .into_iter()
        .flatten()
        .min();
        let start = if quota.is_some() { 0 } else { first };
        match hit {
            // Visited ticks precede h + 2d. Ticks at or beyond lo + 4d lie
            // outside the single-change window. Every image or branch value
            // of such a tick is at or after lo + 3d.
            Some(h) if h < lo + 2 * DAY => {
                let stop = first_index(base, h + DAY, stride).min(cap);
                Some((Reply::At(h), usize::try_from(stop - start).ok()?))
            }
            Some(_) => None,
            None => Some((Reply::Exhausted, usize::try_from(quota? - start).ok()?)),
        }
    }
}
