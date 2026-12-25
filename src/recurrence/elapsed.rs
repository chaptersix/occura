//! Sub-daily rules that step in real time. Local-label shortcuts do not
//! apply: a step is an instant, and BY parts only filter its local reading.
use super::{
    calendar::{DAY, END},
    period::first_index,
    rule::{Freq::*, Until},
    zone::hits,
    Error, Policy, RRule, Reason, SubDaily, Zone,
};

/// The instants `start + k * stride` below `stop`.
pub(super) struct Steps<'a> {
    zone: &'a Zone,
    start: i64,
    stride: i64,
    pub stop: i64,
}

impl<'a> Steps<'a> {
    /// Whether the policy and frequency replace local labels, given a zone.
    pub fn apply(rule: &RRule, policy: Policy) -> bool {
        policy.sub_daily == SubDaily::Elapsed && matches!(rule.freq, Secondly | Minutely | Hourly)
    }
    /// `None` for rules that keep local labels. An error is a property of
    /// the schedule, zone and policy, so compilation reports it first.
    pub fn new(
        rule: &RRule,
        zone: Option<&'a Zone>,
        policy: Policy,
        seed: i64,
    ) -> Result<Option<Self>, Error> {
        let Some(zone) = zone.filter(|_| Self::apply(rule, policy)) else {
            return Ok(None);
        };
        let (unit, finer) = match rule.freq {
            Secondly => (1, false),
            Minutely => (60, !rule.seconds.is_empty()),
            _ => (3600, !rule.minutes.is_empty() || !rule.seconds.is_empty()),
        };
        // An hour or minute of labels can be cut or repeated by a change,
        // so expanding inside it has no evident meaning in real time.
        if finer {
            return Err(Error::Unsupported(Reason::ElapsedSelector));
        }
        let single = |local| match hits(Some(zone), policy, local)? {
            [Some(t), None] => Ok(t),
            _ => Err(Error::Unsupported(Reason::ElapsedInstant)),
        };
        let start = single(seed)?;
        let stop = match rule.until {
            None => END,
            Some(Until::Utc(t)) => t.0 + 1,
            Some(Until::Floating(t) | Until::Date(t)) => single(t)? + 1,
        };
        if stop <= start {
            return Err(Error::Invalid(Reason::UntilBeforeStart));
        }
        Ok(Some(Self {
            zone,
            start,
            stride: unit * i64::from(rule.interval),
            stop,
        }))
    }
    pub fn at(&self, index: i64) -> i64 {
        self.start + index * self.stride
    }
    /// Index of the first step at or after `lo`.
    pub fn seek(&self, lo: i64) -> i64 {
        first_index(self.start, lo, self.stride)
    }
    /// Whether the local reading at `t` passes every BY part. BYSETPOS has
    /// one candidate per step, and DTSTART validation requires it to select
    /// that candidate.
    #[inline(always)]
    pub fn admits(&self, rule: &RRule, t: i64) -> Result<bool, Error> {
        let local = self.zone.reading(t)?;
        if !(0..END).contains(&local) {
            return Err(Error::OutOfRange);
        }
        Ok(rule.admits(local / DAY, local % DAY))
    }
}
