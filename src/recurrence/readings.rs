//! The readings of a rule from any start, for the reader of calendar files.
//!
//! An observance of a VTIMEZONE can have a start that its rule does not generate,
//! which a schedule refuses. No query uses this file.
//!
//! [`RRule::readings`] is public because the reader uses public items only, and
//! hidden because no budget bounds a step of it. Every other entry point has one.
//! The reader bounds the periods of a definition before it asks.
use super::calendar::{date, DAY};
use super::period::{Grid, Product};
use super::rule::Freq::Yearly;
use super::{LocalDateTime, RRule};

impl RRule {
    /// The clock readings that the parts of this rule select from `start`
    /// through `end`, both included, in ascending order and each once. There is
    /// none if `end` is before `start`. Needs the feature `ical`.
    ///
    /// The parts that the rule leaves out come from `start`, and INTERVAL counts
    /// from the period that holds it, as for a DTSTART. But `start` need not be
    /// one of the readings, which [`Schedule`](super::Schedule) requires. If it
    /// is not, it is left out. BYSETPOS counts in whole periods, so also the
    /// readings of the first one that are before `start`.
    ///
    /// COUNT and UNTIL have no effect. An HOURLY, MINUTELY or SECONDLY rule steps
    /// through clock readings, never through elapsed time. A reading has no zone, so one that a zone
    /// skips or repeats is here like any other, once.
    ///
    /// ```
    /// use occura::recurrence::{LocalDateTime, RRule};
    ///
    /// let rule = RRule::parse("FREQ=MONTHLY;BYDAY=1SU")?;
    /// let start = LocalDateTime::new(2024, 1, 1, 2, 0, 0)?;
    /// let end = LocalDateTime::new(2024, 3, 1, 0, 0, 0)?;
    /// let readings: Vec<_> = rule.readings(start, end).collect();
    /// assert_eq!(
    ///     readings,
    ///     [
    ///         LocalDateTime::new(2024, 1, 7, 2, 0, 0)?,
    ///         LocalDateTime::new(2024, 2, 4, 2, 0, 0)?,
    ///     ]
    /// );
    /// # Ok::<(), occura::recurrence::Error>(())
    /// ```
    ///
    /// # Cost
    ///
    /// Each step examines the periods up to the next reading and keeps the
    /// days of one period, at most 366, and of a yearly rule with BYMONTH and
    /// without BYSETPOS only the days of those months, and the positions that BYSETPOS lists. It
    /// does not walk through the readings before `start`. No budget bounds a step: a rule that
    /// selects nothing examines every period through `end`, which for a SECONDLY
    /// rule is every second. Choose `end` with that in mind.
    #[doc(hidden)]
    pub fn readings(
        &self,
        start: LocalDateTime,
        end: LocalDateTime,
    ) -> impl Iterator<Item = LocalDateTime> + '_ {
        let (LocalDateTime(seed), LocalDateTime(end)) = (start, end);
        let grid = Grid::new(self, seed);
        let anchor = date(seed / DAY);
        // The rules of real zones are yearly and name a month. BYMONTH only
        // filters the days of a year, so the other months need no search. A
        // position counts in the whole year.
        let named = self.freq == Yearly && !self.months.is_empty() && self.positions.is_empty();
        let months = move |month: &u8| match named {
            true => self.months.contains(&(*month as i8)),
            false => *month == 1,
        };
        (0..)
            .map_while(move |i| grid.period(i).filter(|period| period.start <= end))
            .flat_map(move |period| {
                let part = move |month| if named { period.only(month) } else { period };
                (1..=12).filter(months).map(part)
            })
            .filter_map(move |period| {
                let product = self.product(seed, anchor, period)?;
                // Only the first year begins before the start. It can have a
                // year of seconds there, so search for the place of the start.
                let first = match period.start < seed {
                    true => at_or_after(&product, seed),
                    false => 0,
                };
                Some((first..product.len()).map(move |i| product.label(i)))
            })
            .flatten()
            .take_while(move |&label| label <= end)
            .map(LocalDateTime)
    }
}

/// The first place of a label at or after `t`, or the length.
fn at_or_after(product: &Product<'_>, t: i64) -> usize {
    let (mut lo, mut hi) = (0, product.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if product.label(mid) < t {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}
