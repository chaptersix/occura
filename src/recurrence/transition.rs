//! Constant-time successor on a plain fixed grid across one isolated
//! offset change. The [model](../../formal/TransitionSeek.lean) proves
//! the branch minimum, the first relevant policy error and the debit.
//! Verus proves that the code below meets the
//! [contract](../../formal/verus/transition_spec.rs).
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
#[cfg(verus_keep_ghost)]
#[allow(unused_imports)]
use vstd::prelude::*;
// Ghost code for Verus. The published package leaves the files out, and an
// ordinary build never looks for them.
#[cfg(verus_keep_ghost)]
#[path = "../../formal/verus/transition_checks.rs"]
mod checks;
#[cfg(verus_keep_ghost)]
#[path = "../../formal/verus/transition_proof.rs"]
mod proof;
#[cfg(verus_keep_ghost)]
#[path = "../../formal/verus/transition_spec.rs"]
mod spec;
#[cfg(verus_keep_ghost)]
pub(super) use proof::index as spec_index;

/// The offset `before` applies strictly before `at`, `after` from `at`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shift {
    pub at: i64,
    pub before: i64,
    pub after: i64,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Reply {
    At(i64),
    Exhausted,
    Fail(Error),
}

/// Ticks `seed + i * stride` on periods `base + i * stride`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug)]
pub(super) struct Lattice {
    pub base: i64,
    pub seed: i64,
    pub stride: i64,
}

/// Every label resolves to at least one image and consumes one COUNT slot.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures r == spec::counts_every_label(policy),
))]
pub(super) fn consumes_every_label(policy: Policy) -> bool {
    !matches!(policy.gap, Gap::Skip | Gap::Error)
        && !matches!(policy.overlap, Overlap::Skip | Overlap::Error)
}

/// The lesser value of those present.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures spec::count(r) == proof::sooner(spec::count(a), spec::count(b)),
))]
fn earlier(a: Option<i64>, b: Option<i64>) -> Option<i64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (Some(x), None) => Some(x),
        (None, _) => b,
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Lattice {
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires
            i64::MIN <= i * self.stride <= i64::MAX,
            i64::MIN <= self.label(i as int) <= i64::MAX,
        ensures r == self.label(i as int),
    ))]
    fn tick(self, i: i64) -> i64 {
        self.seed + i * self.stride
    }
    /// First index whose tick is at or after `x`.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires
            0 < self.stride,
            x > self.seed ==> x - self.seed + self.stride <= i64::MAX,
        ensures r == spec_index(self.seed as int, x as int, self.stride as int),
    ))]
    fn index(self, x: i64) -> i64 {
        first_index(self.seed, x, self.stride)
    }
    /// Least `tick(i) - c` at or after `lo` over `from <= i < to`.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires
            proof::small(self, from as int, c as int, lo as int),
        ensures
            spec::count(r) == proof::least(self, from as int, to as int, c as int, lo as int),
    ))]
    fn least(self, from: i64, to: i64, c: i64, lo: i64) -> Option<i64> {
        let j = from.max(self.index(lo + c));
        #[cfg(verus_keep_ghost)]
        proof! {
            reveal(proof::least);
            proof::least_fits(self, from as int, c as int, lo as int);
        }
        (j < to).then(
            #[cfg_attr(verus_keep_ghost, verus_spec(r: i64 =>
                requires proof::fits(self, j as int, c as int),
                ensures r == self.label(j as int) - c,
            ))]
            || self.tick(j) - c,
        )
    }

    /// The reply of the generic collector for a strict successor at `lo`
    /// with an IANA zone (search envelope of one day on both sides), an
    /// unbounded plain rule without explicit dates, and the given change
    /// as the only one in (lo-3d, lo+5d]. `quota` is the rule COUNT.
    /// Returns the reply and the work units spent before it, or None
    /// where the premises of the model do not hold.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires spec::callable(self, lo as int, shift, quota),
        ensures
            // Not part of the contract. The solver takes it as a step.
            proof::answered(self, lo as int, shift, policy, quota, r),
            spec::contract(self, lo as int, shift, policy, spec::count(quota), r),
    ))]
    pub(super) fn successor(
        self,
        lo: i64,
        shift: Shift,
        policy: Policy,
        quota: Option<i64>,
    ) -> Option<(Reply, usize)> {
        #[cfg(verus_keep_ghost)]
        proof! {
            proof::closed_form(self, lo as int, shift, policy, quota);
        }
        let Self { base, seed, stride } = self;
        if !(0 < stride && stride <= DAY && base <= seed && seed < base + stride)
            || seed > lo - DAY
            || !(4 * DAY..END - 5 * DAY).contains(&lo)
            || ![shift.before, shift.after].iter().all(
                #[cfg_attr(verus_keep_ghost, verus_spec(r: bool =>
                    ensures r == (-DAY < *o < DAY),
                ))]
                |o| (-DAY + 1..DAY).contains(o),
            )
        {
            return None;
        }
        if quota.is_some() && (seed < DAY || !consumes_every_label(policy)) {
            return None;
        }
        // The generic loop seeks the period holding lo - 1d. COUNT
        // starts from the seed instead, since every label consumes.
        let first = (lo - DAY - base) / stride;
        #[cfg(verus_keep_ghost)]
        proof! {
            proof::turns(self, lo as int, shift);
            proof::suspect_fits(self, lo as int, shift);
            proof::early_fits(self, lo as int, shift, quota);
        }
        let cap = quota.unwrap_or(i64::MAX);
        let Shift { at, before, after } = shift;
        let (low, high) = (before.min(after), before.max(after));
        let middle = self.index(at + low).max(first);
        let late = self.index(at + high).max(first);
        let early = self.least(first, middle.min(cap), before, lo);
        let run = {
            #[cfg_attr(verus_keep_ghost, verus_spec(r: (Option<i64>) =>
                requires -DAY < c < DAY,
                ensures spec::count(r) == proof::mid(self, lo as int, shift, quota, c),
            ))]
            |c| self.least(middle, late.min(cap), c, lo)
        };
        let mut fault = None;
        let images = match (after.cmp(&before), policy.gap, policy.overlap) {
            (core::cmp::Ordering::Equal, _, _) => [None, None],
            (core::cmp::Ordering::Greater, gap, _) => match gap {
                Gap::Skip => [None, None],
                Gap::ShiftForward => [run(before), None],
                Gap::ShiftBackward => [run(after), None],
                Gap::Transition if middle < late.min(cap) && at >= lo => [Some(at), None],
                Gap::Transition => [None, None],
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
        #[cfg(verus_keep_ghost)]
        proof! {
            assert((spec::count(images[0]), spec::count(images[1]))
                == proof::middle(self, lo as int, shift, policy, quota)) by {
                reveal(proof::middle);
            }
            assert(fault is Some <==> proof::refusal(shift, policy) is Some);
        }
        if let Some(e) = fault {
            // Without COUNT. Earlier run labels were not relevant, so the
            // cutoff when the first relevant one is visited comes from the
            // run before the change alone.
            let upper = early.unwrap_or(END);
            let j = middle.max(self.index(lo + low));
            if j < late && self.tick(j) - high < upper {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(proof::answer(self, lo as int, shift, policy, quota)
                        == Some((Reply::Fail(e), j - first + 1))) by {
                        reveal(proof::answer);
                        reveal(proof::refused);
                    }
                }
                return Some((Reply::Fail(e), usize::try_from(j - first + 1).ok()?));
            }
        }
        let hit = earlier(
            earlier(early, images[0]),
            earlier(images[1], self.least(late, cap, after, lo)),
        );
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(spec::count(hit) == proof::hit(self, lo as int, shift, policy, quota)) by {
                reveal(proof::hit);
            }
            assert(proof::answer(self, lo as int, shift, policy, quota) == match spec::count(hit) {
                Some(h) if h < lo + 2 * DAY => Some((
                    Reply::At(h as i64),
                    proof::stop(self, quota, h) - self.first(lo as int, spec::count(quota)),
                )),
                Some(_) => None,
                None => Some((Reply::Exhausted, proof::cap(quota))),
            }) by {
                reveal(proof::answer);
                reveal(proof::refused);
            }
        }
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
