//! Paging cursors that keep the COUNT consumed before a restart period.
use super::{
    elapsed::Steps,
    period::Grid,
    query::Retained,
    resolution::{Gap, Overlap, Policy, SubDaily},
    Error, Instant, IntoQueryTime, Limits, Plan, Reason, Zone,
};
use alloc::{collections::VecDeque, string::ToString, vec::Vec};
use core::{
    fmt::{self, Write},
    ops::Range,
    str::FromStr,
};

/// 128-bit FNV-1a. The constants are fixed, so the value is the same in every
/// process and on every platform.
struct Digest(u128);
impl Digest {
    const NEW: Self = Self(0x6c62272e07bb014262b821756295c58d);
    fn bytes(mut self, bytes: &[u8]) -> Self {
        for &b in bytes {
            self.0 = (self.0 ^ u128::from(b)).wrapping_mul(0x1000000000000000000013b);
        }
        self
    }
    fn zone(zone: Option<&Zone>) -> u128 {
        // 0xff cannot occur in UTF-8, so the two names cannot run together.
        // A zone name is never empty, so no zone has a value of its own.
        zone.map_or(Self::NEW, |z| {
            Self::NEW
                .bytes(z.name().as_bytes())
                .bytes(&[0xff])
                .bytes(z.version().as_bytes())
        })
        .0
    }
}
impl Write for Digest {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        *self = Self(self.0).bytes(s.as_bytes());
        Ok(())
    }
}

// Saved cursors hold this number. Never renumber a choice. The exhaustive
// pattern forces a new policy field to be added here.
fn policy_code(policy: Policy) -> u8 {
    let Policy {
        gap,
        overlap,
        sub_daily,
    } = policy;
    let gap = match gap {
        Gap::Skip => 0,
        Gap::ShiftForward => 1,
        Gap::ShiftBackward => 2,
        Gap::Transition => 3,
        Gap::Error => 4,
    };
    let overlap = match overlap {
        Overlap::Earlier => 0,
        Overlap::Later => 1,
        Overlap::Both => 2,
        Overlap::Skip => 3,
        Overlap::Error => 4,
    };
    let sub_daily = match sub_daily {
        SubDaily::LocalLabels => 0,
        SubDaily::Elapsed => 128,
    };
    sub_daily + gap * 16 + overlap
}

const HEADER: &str = "occura1.";
// Header, three 128-bit values, policy, five i64 and COUNT, all in hex.
const LONGEST: usize = 256;

/// A position between two pages of one plan and window, returned by
/// [`Plan::first_page`] and [`Plan::next_page`].
///
/// Besides the last returned instant it holds a restart period and the COUNT
/// used before that period. The next page of a counted rule is evaluated and
/// charged from there instead of from DTSTART.
///
/// # Binding
///
/// A cursor belongs to one [`Schedule::source`](super::Schedule::source)
/// text, one zone name and [`Zone::version`], one [`Policy`] and one window
/// in whole seconds. [`Plan::next_page`] compares all of them and returns
/// [`Error::Invalid`] with [`Reason::CursorSchedule`], [`Reason::CursorZone`],
/// [`Reason::CursorPolicy`] or [`Reason::CursorWindow`] on the first
/// difference. The policy and window are compared exactly. The source text and
/// the zone name with its version are compared by 128-bit FNV-1a hashes, so
/// two unrelated texts agree by accident with a probability near 2⁻¹²⁸. The
/// comparison is of text: an equivalent rule written differently is refused.
/// Two [`Zone::new`] tables with the same name and version but different
/// transitions are not told apart.
///
/// This detects mistakes. It is not a security measure. FNV is not a
/// cryptographic hash, and anyone who can write the text form can create a
/// cursor that passes every check and skips or repeats occurrences. It still
/// cannot cause a panic or exceed the work limit. Authenticate the text if it
/// passes through untrusted hands.
///
/// # Saving
///
/// [`Display`](fmt::Display) and [`FromStr`] convert to and from one line of
/// at most 256 bytes, made of ASCII letters, digits and dots:
///
/// ```text
/// occura1.SCHEDULE.ZONE.POLICY.START.END.LAST.PERIOD.USED.CHECK
/// ```
///
/// Fields are lowercase hexadecimal without leading zeros. START, END and
/// LAST count seconds from 0001-01-01T00:00:00Z. PERIOD and USED are the
/// restart, or both zero to count from DTSTART. CHECK is the FNV-1a hash of
/// the text before its dot and detects damage. The number after `occura` is
/// the version of the format and of the meaning of its fields. Another
/// version is [`Error::Unsupported`] with [`Reason::CursorVersion`]. Any other
/// text that is not a cursor is [`Error::Invalid`] with [`Reason::Cursor`].
/// If a stored cursor is refused, [`Plan::resume`] still accepts the instant
/// from [`Cursor::last`], provided that the results themselves are still valid.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cursor {
    schedule: u128,
    zone: u128,
    policy: u8,
    start: i64,
    end: i64,
    last: i64,
    period: i64,
    used: i64,
}
impl Cursor {
    /// The last instant of the page that returned this cursor.
    pub fn last(&self) -> Instant {
        Instant(self.last)
    }
    fn body(&self, out: &mut impl Write) -> fmt::Result {
        write!(
            out,
            "{HEADER}{:x}.{:x}.{:x}.{:x}.{:x}.{:x}.{:x}.{:x}",
            self.schedule,
            self.zone,
            self.policy,
            self.start,
            self.end,
            self.last,
            self.period,
            self.used
        )
    }
}
impl fmt::Display for Cursor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut check = Digest::NEW;
        self.body(&mut check)?;
        self.body(f)?;
        write!(f, ".{:x}", check.0)
    }
}
impl FromStr for Cursor {
    type Err = Error;
    fn from_str(text: &str) -> Result<Self, Error> {
        const BAD: Error = Error::Invalid(Reason::Cursor);
        if text.len() > LONGEST {
            return Err(BAD);
        }
        let Some(body) = text.strip_prefix(HEADER) else {
            let version = text
                .split_once('.')
                .and_then(|(head, _)| head.strip_prefix("occura"));
            return Err(match version {
                Some(v) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => {
                    Error::Unsupported(Reason::CursorVersion)
                }
                _ => BAD,
            });
        };
        let mut fields = body.split('.');
        let mut wide = || {
            let field = fields.next().ok_or(BAD)?;
            u128::from_str_radix(field, 16).map_err(|_| BAD)
        };
        let small = |n: u128| i64::try_from(n).map_err(|_| BAD);
        let cursor = Self {
            schedule: wide()?,
            zone: wide()?,
            policy: wide()?.try_into().map_err(|_| BAD)?,
            start: small(wide()?)?,
            end: small(wide()?)?,
            last: small(wide()?)?,
            period: small(wide()?)?,
            used: small(wide()?)?,
        };
        // Printing again covers the check, the field count and the spelling.
        // Ranges are checked against the plan in next_page. Only `last` is
        // readable before that, so keep it inside the instant domain.
        let valid = (0..super::calendar::END).contains(&cursor.last) && cursor.to_string() == text;
        valid.then_some(cursor).ok_or(BAD)
    }
}

/// One page of a window with its [`Cursor`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CursorPage {
    pub items: Vec<Instant>,
    /// When present, pass it to [`Plan::next_page`] with the same window.
    pub more: Option<Cursor>,
}

struct Mark {
    /// Every label of an earlier period lies before this one.
    start: i64,
    period: i64,
    used: i64,
}

// The restart must be a period whose start can no longer hide an occurrence
// after the last item L. Labels of earlier periods are below its start S, and
// no offset is under `min`, so whatever the policy does with a gap or fold
// their images are at most S - 1 - min. Thus S <= L + 1 + min leaves nothing
// after L behind, even if a later label has an earlier image. Labels from S on
// are resolved again. Their images up to L fall below the new lower bound, so
// merged, repeated, removed and explicit instants cannot appear twice. COUNT is
// recorded between periods, where no label is half used. It is exact there:
// all earlier images are below the page cutoff, so none was left unresolved.
//
// L is known only when the page ends. Keep the marks that can still be chosen.
struct Trail {
    marks: VecDeque<Mark>,
    min: i64,
    max: i64,
    cap: usize,
}
impl Trail {
    fn mark(&mut self, period: i64, used: i64, start: i64, out: &Retained) {
        // The final last item is at least the present one or an image of a
        // label not yet visited.
        let last = out.last_item(self.cap);
        let floor = last.map_or(start - self.max, |t| t.min(start - self.max));
        // Nothing precedes the first period.
        let start = if period == 0 { i64::MIN } else { start };
        // The last item only decreases once the page is full. For short
        // periods in a zone, thin the marks to about 32. That restarts at
        // most 1.5 hours earlier than necessary.
        let spacing = (self.max - self.min) / 32;
        if last.is_none_or(|t| start <= self.reach(t))
            && self
                .marks
                .back()
                .is_none_or(|m| m.start.saturating_add(spacing) <= start)
        {
            self.marks.push_back(Mark {
                start,
                period,
                used,
            });
        }
        while self
            .marks
            .get(1)
            .is_some_and(|m| m.start <= self.reach(floor))
        {
            self.marks.pop_front();
        }
    }
    fn reach(&self, last: i64) -> i64 {
        last + 1 + self.min
    }
    fn latest(&self, last: i64) -> Option<(i64, i64)> {
        self.marks
            .iter()
            .rev()
            .find(|m| m.start <= self.reach(last))
            .map(|m| (m.period, m.used))
    }
}
impl Retained {
    /// The last item of the page, once `cap` minus one instants are known.
    /// The final instant of a full set is the lookahead.
    fn last_item(&self, cap: usize) -> Option<i64> {
        match self {
            Self::Page(set) => set.iter().nth_back((set.len() + 1).checked_sub(cap)?),
            Self::Point(_) => None,
        }
        .copied()
    }
}

impl Plan {
    /// The grid that a restart indexes, or `None` to resume by instant.
    ///
    /// Uncounted rules seek directly and plain fixed UTC rules compute their
    /// rank, so neither needs a restart. Elapsed-time rules step by instant,
    /// not through [`Grid`] periods in local order, so a restart has no
    /// meaning for them. Any other such mode must return `None` here too.
    fn restart_grid(&self) -> Option<(Grid, i64)> {
        let (rule, seed) = (self.schedule.rule.as_ref()?, self.schedule.start?);
        let limit = i64::from(rule.count?);
        if self.zone.is_some() && Steps::apply(rule, self.policy) {
            return None;
        }
        let grid = Grid::new(rule, seed);
        let ranked = self.zone.is_none() && rule.plain() && grid.fixed();
        (!ranked).then_some((grid, limit))
    }
    fn offsets(&self) -> (i64, i64) {
        self.zone.as_ref().map_or((0, 0), |z| (z.min, z.max))
    }
    /// First page of a window, with a [`Cursor`] for [`Plan::next_page`].
    ///
    /// The items, errors and work are those of [`Plan::window_with`].
    ///
    /// ```
    /// use occura::recurrence::{Cursor, Instant, Limits, Schedule};
    ///
    /// let s = Schedule::parse("DTSTART:20240101T090000Z\nRRULE:FREQ=MONTHLY;COUNT=5")?;
    /// let plan = s.compile()?;
    /// let window = Instant::utc(2024, 1, 1, 0, 0, 0)?..Instant::utc(2025, 1, 1, 0, 0, 0)?;
    /// let limits = Limits { work: 100, items: 2 };
    /// let mut page = plan.first_page(window.clone(), limits)?;
    /// let mut items = page.items;
    /// while let Some(cursor) = page.more {
    ///     let saved = cursor.to_string();
    ///     let cursor: Cursor = saved.parse()?;
    ///     page = plan.next_page(window.clone(), &cursor, limits)?;
    ///     items.append(&mut page.items);
    /// }
    /// assert_eq!(items, plan.window(window)?.items);
    /// # Ok::<(), occura::recurrence::Error>(())
    /// ```
    pub fn first_page<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        limits: Limits,
    ) -> Result<CursorPage, Error> {
        let start = self.bind(window)?;
        self.page_from(start.start, start, limits)
    }
    /// Continue a window after `cursor`, with the same schedule, zone snapshot,
    /// policy and window.
    ///
    /// The items are those of [`Plan::resume`] after [`Cursor::last`]. A rule
    /// with COUNT is charged from the restart period, which is about the
    /// period of the last item, or up to two days earlier in an IANA zone.
    /// The work never exceeds that of [`Plan::resume`]. Uncounted rules,
    /// schedules without a rule and rules in
    /// [elapsed time](super::SubDaily::Elapsed) cost the same in both. With
    /// BY parts and COUNT, the latter are counted from DTSTART every time.
    ///
    /// # Errors
    ///
    /// See [`Cursor`] for the reasons returned when the cursor belongs to
    /// something else. [`Reason::Cursor`] means that its last instant or
    /// restart is impossible for this plan.
    pub fn next_page<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        cursor: &Cursor,
        limits: Limits,
    ) -> Result<CursorPage, Error> {
        let own = self.bind(window)?;
        for (same, reason) in [
            (cursor.schedule == own.schedule, Reason::CursorSchedule),
            (cursor.zone == own.zone, Reason::CursorZone),
            (cursor.policy == own.policy, Reason::CursorPolicy),
            (
                (cursor.start, cursor.end) == (own.start, own.end),
                Reason::CursorWindow,
            ),
            ((own.start..own.end).contains(&cursor.last), Reason::Cursor),
            (self.valid_restart(cursor), Reason::Cursor),
        ] {
            if !same {
                return Err(Error::Invalid(reason));
            }
        }
        self.page_from(cursor.last + 1, cursor.clone(), limits)
    }
    // The bound on the period is the rule stated at Trail. It also keeps the
    // period arithmetic inside the civil range. Every period from there on is
    // charged as usual, so no accepted cursor escapes the work limit.
    fn valid_restart(&self, cursor: &Cursor) -> bool {
        if (cursor.period, cursor.used) == (0, 0) {
            return true;
        }
        let reach = cursor.last + 1 + self.offsets().0;
        self.restart_grid().is_some_and(|(grid, limit)| {
            (1..=grid.seek(reach)).contains(&cursor.period) && (0..=limit).contains(&cursor.used)
        })
    }
    fn bind<T: IntoQueryTime>(&self, window: Range<T>) -> Result<Cursor, Error> {
        let (lo, hi) = (
            window.start.into_query_time()?,
            window.end.into_query_time()?,
        );
        if lo > hi {
            return Err(Error::Invalid(Reason::RangeOrPageSize));
        }
        Ok(Cursor {
            schedule: Digest::NEW.bytes(self.schedule.source.as_bytes()).0,
            zone: Digest::zone(self.zone.as_ref()),
            policy: policy_code(self.policy),
            start: lo.ceil(),
            end: hi.ceil(),
            last: 0,
            period: 0,
            used: 0,
        })
    }
    fn page_from(&self, lo: i64, from: Cursor, l: Limits) -> Result<CursorPage, Error> {
        if l.items == 0 {
            return Err(Error::Invalid(Reason::RangeOrPageSize));
        }
        if l.items > 65536 {
            return Err(Error::InputLimit);
        }
        let (min, max) = self.offsets();
        let cap = l.items + 1;
        let mut trail = Trail {
            marks: VecDeque::new(),
            min,
            max,
            cap,
        };
        let restarts = self.restart_grid().is_some();
        let restart = (from.period, from.used);
        let found = self.collect_from(
            restart,
            |period, used, start, out| {
                if restarts {
                    trail.mark(period, used, start, out)
                }
            },
            lo..from.end,
            cap,
            l.work,
        )?;
        let Retained::Page(mut ts) = found else {
            unreachable!()
        };
        let mut more = None;
        if ts.len() > l.items {
            ts.pop_last();
            more = ts.last().map(|&last| {
                // The previous restart stays sound for a later last item.
                let (period, used) = trail.latest(last).unwrap_or(restart);
                Cursor {
                    last,
                    period,
                    used,
                    ..from
                }
            });
        }
        Ok(CursorPage {
            items: ts.into_iter().map(Instant).collect(),
            more,
        })
    }
}

#[cfg(all(test, not(kani)))]
mod tests {
    use super::*;
    use alloc::collections::BTreeSet;

    #[test]
    fn the_trail_stays_short_and_near() {
        const DAY: i64 = 86400;
        for (min, max) in [(0, 0), (-1, 0), (-18000, -14400), (-DAY, DAY)] {
            let mut trail = Trail {
                marks: VecDeque::new(),
                min,
                max,
                cap: 9,
            };
            let mut found = BTreeSet::new();
            for s in 0..5 * DAY {
                trail.mark(s, s, s, &Retained::Page(found.clone()));
                assert!(trail.marks.len() <= 70, "{min} {max} {s}");
                if s % DAY == 0 {
                    found.extend([s - min, s - max]);
                }
            }
            for last in [3 * DAY, 4 * DAY] {
                let (period, used) = trail.latest(last - max).unwrap_or((0, 0));
                assert_eq!(period, used);
                assert!(period <= last - max + 1 + min);
            }
        }
        assert_eq!(
            Digest::NEW.bytes(b"a").0,
            0xd228cb696f1a8caf78912b704e4a8964
        );
    }
}
