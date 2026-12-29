use alloc::string::{String, ToString};
use core::fmt;
use occura::recurrence::{Error, Reason};

/// The status of a call. The numbers are part of the contract: a number never
/// changes its meaning, and new ones can be added. See docs/host.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[repr(u32)]
pub enum Status {
    /// The call has a value, which `Ok` holds.
    Ok = 0,
    /// No occurrence: the schedule has no rule and holds no dates at all.
    KnownEmpty = 1,
    /// No later occurrence through year 9999. Also the answer after the last
    /// date of a schedule without a rule. For
    /// [`Handle::previous`](crate::Handle::previous), no earlier occurrence.
    Exhausted = 2,
    /// The input breaks the grammar or a range.
    Invalid = 3,
    /// The input is outside the supported subset.
    Unsupported = 4,
    /// A zone is needed, unknown, or not the one that the text names.
    MissingZone = 5,
    /// An instant or local time is outside years 1 through 9999.
    OutOfRange = 6,
    /// The text or the page size is over its limit.
    InputLimit = 7,
    /// The effort limit ran out before the answer was known.
    BudgetExceeded = 8,
    /// DTSTART is not an instance of its rule.
    Unsynchronized = 9,
    /// A local time in a gap, under a policy that rejects it.
    MissingTime = 10,
    /// A local time in an overlap, under a policy that rejects it.
    RepeatedTime = 11,
    /// A batch stopped before this row. The call says where to continue.
    NotAttempted = 12,
}

impl Status {
    /// Every status, in the order of its code.
    pub const ALL: &'static [Self] = &[
        Self::Ok,
        Self::KnownEmpty,
        Self::Exhausted,
        Self::Invalid,
        Self::Unsupported,
        Self::MissingZone,
        Self::OutOfRange,
        Self::InputLimit,
        Self::BudgetExceeded,
        Self::Unsynchronized,
        Self::MissingTime,
        Self::RepeatedTime,
        Self::NotAttempted,
    ];

    /// The status of any result of this crate.
    pub fn of<T>(result: &Result<T, Stop>) -> Self {
        result
            .as_ref()
            .map_or_else(|stop| stop.status, |_| Self::Ok)
    }

    /// The fixed number.
    pub const fn code(self) -> u32 {
        self as u32
    }

    /// The status with this [code](Self::code), or nothing for an unknown one.
    pub fn from_code(code: u32) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|status| status.code() == code)
    }

    /// A stable name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::KnownEmpty => "known-empty",
            Self::Exhausted => "exhausted",
            Self::Invalid => "invalid",
            Self::Unsupported => "unsupported",
            Self::MissingZone => "missing-zone",
            Self::OutOfRange => "out-of-range",
            Self::InputLimit => "input-limit",
            Self::BudgetExceeded => "budget-exceeded",
            Self::Unsynchronized => "unsynchronized",
            Self::MissingTime => "missing-time",
            Self::RepeatedTime => "repeated-time",
            Self::NotAttempted => "not-attempted",
        }
    }
}

/// Why an input was refused. The displayed text can change, the code cannot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Detail {
    /// The status says everything.
    None,
    /// The engine reported an error without a number here.
    Unlisted,
    /// No format has this name.
    UnknownFormat,
    /// No policy has this name.
    UnknownPolicy,
    /// A start was given to a format whose text has none or its own.
    UnexpectedStart,
    /// The arguments of a batch call do not fit together.
    BatchShape,
    /// The previous occurrence is defined for the cron formats only.
    PreviousQuery,
    /// The end of an occurrence by its start, which a row of a calendar file does
    /// not have.
    #[cfg(feature = "ical")]
    EndQuery,
    /// No choice of the zones of a calendar file has this name.
    #[cfg(feature = "ical")]
    UnknownZones,
    /// The engine's reason.
    Engine(Reason),
}

impl Detail {
    /// The fixed number.
    pub fn code(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Unlisted => 1,
            Self::UnknownFormat => 2,
            Self::UnknownPolicy => 3,
            Self::UnexpectedStart => 4,
            Self::BatchShape => 5,
            Self::PreviousQuery => 6,
            #[cfg(feature = "ical")]
            Self::EndQuery => 7,
            #[cfg(feature = "ical")]
            Self::UnknownZones => 8,
            Self::Engine(reason) => reason_code(reason).unwrap_or(1),
        }
    }

    /// The reason with this [code](Self::code), or nothing for an unknown one.
    /// Without the feature `ical`, the codes of its reasons are unknown.
    pub fn from_code(code: u32) -> Option<Self> {
        Some(match code {
            0 => Self::None,
            1 => Self::Unlisted,
            2 => Self::UnknownFormat,
            3 => Self::UnknownPolicy,
            4 => Self::UnexpectedStart,
            5 => Self::BatchShape,
            6 => Self::PreviousQuery,
            #[cfg(feature = "ical")]
            7 => Self::EndQuery,
            #[cfg(feature = "ical")]
            8 => Self::UnknownZones,
            code => Self::Engine(engine_reason(code)?),
        })
    }
}

impl fmt::Display for Detail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => Ok(()),
            Self::Unlisted => f.write_str("unlisted engine error"),
            Self::UnknownFormat => f.write_str("unknown format name"),
            Self::UnknownPolicy => f.write_str("unknown policy name"),
            Self::UnexpectedStart => f.write_str("start with a format that takes none"),
            Self::BatchShape => f.write_str("batch columns, outputs or row range do not fit"),
            Self::PreviousQuery => f.write_str("previous occurrence of an RRULE format"),
            #[cfg(feature = "ical")]
            Self::EndQuery => f.write_str("end of an occurrence of a calendar file by its start"),
            #[cfg(feature = "ical")]
            Self::UnknownZones => f.write_str("unknown name for the choice of zones"),
            Self::Engine(reason) => reason.fmt(f),
        }
    }
}

/// A result without a value: its status and the reason for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Stop {
    /// Never [`Status::Ok`].
    pub status: Status,
    /// The secondary code. [`Detail::None`] unless the status is
    /// [`Status::Invalid`] or [`Status::Unsupported`].
    pub detail: Detail,
}

impl Stop {
    pub(crate) const fn new(status: Status, detail: Detail) -> Self {
        Self { status, detail }
    }
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.status.name())?;
        match self.detail {
            Detail::None => Ok(()),
            detail => write!(f, ": {detail}"),
        }
    }
}
impl core::error::Error for Stop {}

/// The text of a status code and a reason code, such as those of a row of a
/// [batch](crate::Batch): the displayed [`Stop`], and `ok` for the codes of a
/// value. Nothing if either code is unknown. The codes are not checked against
/// each other.
pub fn status_message(status: u32, reason: u32) -> Option<String> {
    let status = Status::from_code(status)?;
    let detail = Detail::from_code(reason)?;
    Some(Stop::new(status, detail).to_string())
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        let status = match error {
            Error::Invalid(reason) => {
                return Self::new(Status::Invalid, Detail::Engine(reason));
            }
            Error::Unsupported(reason) => {
                return Self::new(Status::Unsupported, Detail::Engine(reason));
            }
            Error::MissingZone => Status::MissingZone,
            Error::OutOfRange => Status::OutOfRange,
            Error::InputLimit => Status::InputLimit,
            Error::BudgetExceeded => Status::BudgetExceeded,
            Error::MissingTime => Status::MissingTime,
            Error::RepeatedTime => Status::RepeatedTime,
            Error::Unsynchronized => Status::Unsynchronized,
            // Error is non-exhaustive. A test finds a variant missing here.
            _ => return Self::new(Status::Unsupported, Detail::Unlisted),
        };
        Self::new(status, Detail::None)
    }
}

macro_rules! reason_codes {
    ($($(#[$when:meta])* $code:literal = $name:ident,)*) => {
        fn reason_code(reason: Reason) -> Option<u32> {
            match reason {
                $($(#[$when])* Reason::$name => Some($code),)*
                // Reason is non-exhaustive. A test finds one missing here.
                _ => None,
            }
        }
        fn engine_reason(code: u32) -> Option<Reason> {
            match code {
                $($(#[$when])* $code => Some(Reason::$name),)*
                _ => None,
            }
        }
        #[cfg(test)]
        const REASONS: &[(u32, Reason)] = &[$($(#[$when])* ($code, Reason::$name),)*];
    };
}

// Append a new reason with the next number. It has the same place in the engine.
reason_codes! {
    100 = Cursor,
    101 = CursorVersion,
    102 = CursorSchedule,
    103 = CursorZone,
    104 = CursorPolicy,
    105 = CursorWindow,
    106 = RangeOrPageSize,
    107 = Nanosecond,
    108 = FractionalInstant,
    109 = ClockPrecision,
    110 = ExpectedUtc,
    111 = DateTimeSyntax,
    112 = DateSyntax,
    113 = DateOrTime,
    114 = LeapSecond,
    115 = ZoneIdentity,
    116 = ZoneOffset,
    117 = TransitionOrder,
    118 = TransitionSpacing,
    119 = Tzif,
    120 = Tzid,
    121 = ContentLine,
    122 = Property,
    123 = MultipleRules,
    124 = Parameter,
    125 = EmptyParameter,
    126 = DuplicateParameter,
    127 = ParameterQuotes,
    128 = ValueType,
    129 = DateParameters,
    130 = MixedTimeBases,
    131 = DuplicateStart,
    132 = MissingStart,
    133 = NonAsciiRule,
    134 = RuleWhitespace,
    135 = RulePart,
    136 = EmptyRulePart,
    137 = DuplicateRulePart,
    138 = Frequency,
    139 = MissingFrequency,
    140 = PositiveInteger,
    141 = SelectorSyntax,
    142 = SelectorRange,
    143 = Weekday,
    144 = WeekStart,
    145 = OrdinalSyntax,
    146 = OrdinalRange,
    147 = ClockSyntax,
    148 = ClockRange,
    149 = CountWithUntil,
    150 = WeeklyMonthDay,
    151 = OrdinalWeekday,
    152 = WeekNumberFrequency,
    153 = YearDayFrequency,
    154 = PositionAlone,
    155 = PositionWithoutDate,
    156 = UntilType,
    157 = UntilBeforeStart,
    158 = SubdailyDate,
    159 = ElapsedSelector,
    160 = ElapsedInstant,
    161 = CronPolicy,
    162 = CronBackwardChange,
    163 = CronReboot,
    164 = CronEvery,
    165 = CronLowercase,
    166 = CronFiveFields,
    167 = CronSixFields,
    168 = CronSixOrSevenFields,
    169 = CronExtraFields,
    170 = CronPosixItem,
    171 = CronValueRange,
    172 = CronDescendingRange,
    173 = CronDescendingYears,
    174 = CronToken,
    175 = CronLongToken,
    176 = CronMissingToken,
    177 = CronRandomItem,
    178 = CronMissingRangeEnd,
    179 = CronStepOnValue,
    180 = CronMissingStep,
    181 = CronZeroStep,
    182 = CronStep,
    183 = CronStepTooLarge,
    184 = CronStepExceedsRange,
    185 = CronStepOnName,
    186 = CronStepOnWrap,
    187 = CronWeekdayStep,
    188 = CronTrailingCharacters,
    189 = CronDollarDay,
    190 = CronMacro,
    191 = CronDescriptor,
    192 = CronCharacter,
    193 = CronParenthesis,
    194 = CronZoneInSchedule,
    195 = CronNumber,
    196 = CronNumberRange,
    197 = CronRange,
    198 = CronWrappingRange,
    199 = CronMixedRange,
    200 = CronHyphens,
    201 = CronSlashes,
    202 = CronStarRange,
    203 = CronNoItems,
    204 = CronEmptyItem,
    205 = CronQuestionMark,
    206 = CronOneQuestionMark,
    207 = CronBothQuestionMarks,
    208 = CronLongName,
    209 = CronYearRange,
    210 = CronSpecialForm,
    211 = CronLastWeekday,
    212 = CronLastOffset,
    213 = CronLastOffsetSmall,
    214 = CronLastOffsetLarge,
    215 = CronNearestDay,
    216 = CronNearestLarge,
    217 = CronNthWeekday,
    218 = TemporalRangeStart,
    219 = TemporalRangeEnd,
    220 = TemporalRangeStep,
    221 = TemporalComment,
    222 = TemporalZeroInterval,
    223 = TemporalIntervalPhase,
    224 = CronDottedI,
    225 = CronFiveToSevenFields,
    226 = CronComment,
    227 = CronZonePrefix,
    228 = CronEmptyZone,
    229 = CronZoneOnEvery,
    230 = CronZoneConflict,
    231 = CronEveryWord,
    232 = CronEveryInterval,
    233 = CronDuration,
    234 = CronDurationUnit,
    235 = CronDurationRange,
    236 = CronFractionalDuration,
    237 = CronShortInterval,
    238 = CronIntervalPhase,
    239 = TemporalZoneConflict,
    240 = DuplicateEnd,
    241 = DuplicateDuration,
    242 = EndWithDuration,
    243 = EndNotLater,
    244 = DurationSyntax,
    245 = NegativeDuration,
    246 = ZeroLength,
    247 = DateLength,
    248 = ExistingLength,
    #[cfg(feature = "ical")]
    249 = IcalStructure,
    #[cfg(feature = "ical")]
    250 = IcalVersion,
    #[cfg(feature = "ical")]
    251 = IcalScale,
    252 = IcalRepeated,
    #[cfg(feature = "ical")]
    253 = IcalUid,
    #[cfg(feature = "ical")]
    254 = IcalSequence,
    #[cfg(feature = "ical")]
    255 = IcalMaster,
    #[cfg(feature = "ical")]
    256 = IcalOffset,
    #[cfg(feature = "ical")]
    257 = IcalOnset,
    #[cfg(feature = "ical")]
    258 = IcalObservance,
    #[cfg(feature = "ical")]
    259 = IcalConflict,
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{collections::BTreeSet, format, vec::Vec};

    const CONTRACT: &str = include_str!("../../docs/host.md");

    /// The cells of each row of the table under a heading of docs/host.md.
    fn rows(heading: &str) -> Vec<Vec<&'static str>> {
        let (_, body) = CONTRACT.split_once(&format!("\n{heading}\n")).unwrap();
        let body = body.split("\n#").next().unwrap();
        let rows = body.lines().filter(|l| l.starts_with("| ")).skip(1);
        rows.map(|l| l.trim_matches('|').split('|').map(str::trim).collect())
            .collect()
    }

    /// The reasons of this crate. The engine's are in `REASONS`.
    const OWN: &[Detail] = &[
        Detail::None,
        Detail::Unlisted,
        Detail::UnknownFormat,
        Detail::UnknownPolicy,
        Detail::UnexpectedStart,
        Detail::BatchShape,
        Detail::PreviousQuery,
        #[cfg(feature = "ical")]
        Detail::EndQuery,
        #[cfg(feature = "ical")]
        Detail::UnknownZones,
    ];

    #[test]
    fn status_codes_round_trip() {
        for &status in Status::ALL {
            assert_eq!(Status::from_code(status.code()), Some(status));
        }
        let known = (0..1_000).filter(|&code| Status::from_code(code).is_some());
        assert_eq!(known.count(), Status::ALL.len());
        assert_eq!(Status::from_code(u32::MAX), None);
    }

    #[test]
    fn reason_codes_round_trip() {
        let engine = REASONS.iter().map(|&(_, reason)| Detail::Engine(reason));
        let all: Vec<_> = OWN.iter().copied().chain(engine).collect();
        for &detail in &all {
            assert_eq!(Detail::from_code(detail.code()), Some(detail));
        }
        let known = (0..1_000).filter(|&code| Detail::from_code(code).is_some());
        assert_eq!(known.count(), all.len());
        assert_eq!(Detail::from_code(u32::MAX), None);
    }

    #[test]
    fn messages_of_codes() {
        assert_eq!(status_message(0, 0).as_deref(), Some("ok"));
        assert_eq!(status_message(8, 0).as_deref(), Some("budget-exceeded"));
        assert_eq!(
            status_message(3, 138).as_deref(),
            Some("invalid: frequency")
        );
        let stop = Stop::new(Status::Unsupported, Detail::UnknownFormat);
        assert_eq!(status_message(4, 2), Some(stop.to_string()));
        assert_eq!(status_message(13, 0), None);
        assert_eq!(status_message(3, 9), None);
    }

    #[test]
    fn documented_status_codes() {
        let documented: Vec<_> = rows("## Status codes")
            .iter()
            .map(|r| (r[0].parse().unwrap(), r[1].trim_matches('`')))
            .collect();
        let actual: Vec<_> = Status::ALL.iter().map(|s| (s.code(), s.name())).collect();
        assert_eq!(documented, actual);
    }

    /// The engine ranks the faults of a set by the place of a reason, and docs/engine.md
    /// says by its code.
    #[test]
    fn reasons_have_the_order_of_their_codes() {
        let ordered = |pair: &[(u32, Reason)]| {
            pair[0].0 < pair[1].0 && (pair[0].1 as u32) < (pair[1].1 as u32)
        };
        assert!(REASONS.windows(2).all(ordered));
    }

    #[test]
    fn documented_reason_codes() {
        let documented = rows("## Reason codes");
        let documented = documented
            .iter()
            .map(|r| (r[0].parse().unwrap(), r[1].trim_matches('`').into()));
        // A `Series` gives `IcalRepeated` too.
        let calendar = |name: &str| {
            name.starts_with("Ical") && name != "IcalRepeated"
                || matches!(name, "EndQuery" | "UnknownZones")
        };
        let documented: Vec<(u32, String)> = documented
            .filter(|(_, name): &(u32, String)| cfg!(feature = "ical") || !calendar(name))
            .collect();
        let own = OWN.iter().map(|d| (d.code(), format!("{d:?}")));
        let engine = REASONS.iter().map(|(n, r)| (*n, format!("{r:?}")));
        let actual: Vec<_> = own.chain(engine).collect();
        assert_eq!(documented, actual);
        let codes: BTreeSet<_> = actual.iter().map(|(n, _)| n).collect();
        assert_eq!(codes.len(), actual.len(), "a code is used twice");
    }

    /// The engine's enums are non-exhaustive, so the compiler cannot say
    /// that a variant has no number. Read their source instead.
    #[test]
    fn every_engine_error_and_reason_has_a_code() {
        let source = include_str!("../../src/recurrence/reason.rs");
        let list = source.split_once("\nreasons! {\n").unwrap().1;
        // The reasons of the calendar reader do not exist without its feature.
        let calendar = cfg!(feature = "ical");
        let mut names = BTreeSet::new();
        let mut absent = false;
        for line in list.lines().map(str::trim) {
            if line == "#[cfg(feature = \"ical\")]" {
                absent = !calendar;
            } else if let Some((name, _)) = line.split_once(" = ") {
                if !std::mem::take(&mut absent) {
                    names.insert(String::from(name));
                }
            }
        }
        let listed = REASONS.iter().map(|(_, r)| format!("{r:?}")).collect();
        assert_eq!(names, listed);

        let source = include_str!("../../src/recurrence/mod.rs");
        let body = source.split_once("pub enum Error {\n").unwrap().1;
        let body = body.split("\n}").next().unwrap();
        let variants = body.lines().map(str::trim).filter(|l| !l.starts_with("//"));
        // Statuses 0, 1, 2 and 12 are not errors.
        let mut statuses: Vec<String> = Status::ALL[3..12]
            .iter()
            .map(|s| format!("{s:?}"))
            .collect();
        let mut variants: Vec<String> = variants
            .map(|l| l.split(['(', ',']).next().unwrap().into())
            .collect();
        statuses.sort();
        variants.sort();
        assert_eq!(variants, statuses);
    }
}
