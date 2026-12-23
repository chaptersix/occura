//! Reading and comparing `Cron` values.
use super::super::Weekday;
use super::fields::{self, FIRST_YEAR};
use super::Cron;
use core::hash::{Hash, Hasher};

/// How the month, day-of-month and day-of-week predicates of a [`Cron`]
/// combine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DayRule {
    /// Month, day of month and day of week must all match.
    All,
    /// The month must match, and either day field.
    Either,
    /// The literal POSIX reading: month and day of month, or day of week.
    Posix,
}

/// The set bits of `mask`, ascending.
fn bits(mask: u64) -> impl Iterator<Item = u8> {
    (0..64).filter(move |&i| mask & (1 << i) != 0)
}

/// `day` counts from Sunday.
fn weekday(day: u8) -> Weekday {
    Weekday::from_monday((day + 6) % 7)
}

/// The values are those the expression selects after its dialect's defaults,
/// names and ranges have been applied. See docs/cron.md.
impl Cron {
    /// Selected seconds. Only zero in a dialect without the field.
    pub fn seconds(&self) -> impl Iterator<Item = u8> + '_ {
        bits(self.fields.seconds)
    }
    pub fn minutes(&self) -> impl Iterator<Item = u8> + '_ {
        bits(self.fields.minutes)
    }
    pub fn hours(&self) -> impl Iterator<Item = u8> + '_ {
        bits(self.fields.hours.into())
    }
    /// Selected months, 1 through 12.
    pub fn months(&self) -> impl Iterator<Item = u8> + '_ {
        bits(self.fields.months.into())
    }
    /// The years of a Quartz or EventBridge expression, or `None` in a
    /// dialect that matches every year.
    pub fn years(&self) -> Option<impl Iterator<Item = u16> + '_> {
        let words = self.fields.years.as_ref()?;
        Some(words.iter().zip(0u16..).flat_map(|(&word, i)| {
            bits(word).map(move |bit| FIRST_YEAR as u16 + 64 * i + u16::from(bit))
        }))
    }
    /// Days of the month selected by number. The `L` and `W` forms are
    /// reported separately.
    pub fn days_of_month(&self) -> impl Iterator<Item = u8> + '_ {
        bits(self.fields.dom.days.into())
    }
    /// `L-n`: `n` days before the last day of the month. `L` is zero.
    pub fn last_day_offset(&self) -> Option<u8> {
        self.fields.dom.last
    }
    /// `LW`: the last Monday through Friday of the month.
    pub fn last_weekday(&self) -> bool {
        self.fields.dom.last_weekday
    }
    /// `nW`: the Monday through Friday nearest day `n` of the month.
    pub fn nearest_weekday(&self) -> Option<u8> {
        self.fields.dom.nearest
    }
    /// Days of the week selected by name or number, Monday first. The `nL`
    /// and `n#k` forms are reported separately.
    pub fn days_of_week(&self) -> impl Iterator<Item = Weekday> + '_ {
        Weekday::ALL
            .into_iter()
            .filter(|&day| self.fields.dow.days & (1 << ((day as u8 + 1) % 7)) != 0)
    }
    /// `nL`: the last such day of the week in the month.
    pub fn last_day_of_week(&self) -> Option<Weekday> {
        self.fields.dow.last.map(weekday)
    }
    /// `n#k`: the `k`-th such day of the week in the month.
    pub fn nth_day_of_week(&self) -> Option<(Weekday, u8)> {
        self.fields.dow.nth.map(|(day, k)| (weekday(day), k))
    }
    pub fn day_rule(&self) -> DayRule {
        match self.fields.rule {
            fields::DayRule::All => DayRule::All,
            fields::DayRule::Either => DayRule::Either,
            fields::DayRule::Posix => DayRule::Posix,
        }
    }
    /// Vixie only: the minute or hour field begins with `*`, or the macro is
    /// `@hourly`. It changes the default resolution at DST changes.
    pub fn wildcard_time(&self) -> bool {
        self.wildcard
    }
}

/// Equal expressions have the same dialect, selected values, [`DayRule`],
/// [`Cron::wildcard_time`], zone name and comment. Other spelling does not
/// matter. Expressions of one
/// dialect that match the same labels through different fields, and equal
/// fields under different dialects, are unequal.
impl PartialEq for Cron {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            source: _,
            dialect,
            fields,
            wildcard,
            // Where the source holds these. The text itself is compared.
            zone: _,
            comment: _,
        } = self;
        *dialect == other.dialect
            && *fields == other.fields
            && *wildcard == other.wildcard
            && self.zone_name() == other.zone_name()
            && self.comment() == other.comment()
    }
}
impl Eq for Cron {}
impl Hash for Cron {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let Self {
            source: _,
            dialect,
            fields,
            wildcard,
            zone: _,
            comment: _,
        } = self;
        dialect.hash(state);
        fields.hash(state);
        wildcard.hash(state);
        self.zone_name().hash(state);
        self.comment().hash(state);
    }
}
