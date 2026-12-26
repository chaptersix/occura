// Why an input was refused. Standalone verification crates include this file.
use core::fmt;

macro_rules! reasons {
    ($($(#[$when:meta])* $name:ident = $text:literal,)*) => {
        /// The cause carried by `Error::Invalid` and `Error::Unsupported`.
        /// Match on the variant. The displayed text can change. Variants
        /// that start with `Cron` come only from cron text, in `cron` or
        /// in a `temporal::CronString`, and those that start with
        /// `Temporal` only from `temporal`. Those that start with `Ical`
        /// come only from `ical` and exist only with that feature, except
        /// `IcalRepeated`, which a `Series` gives too.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
        pub enum Reason {
            $($(#[$when])* #[doc = $text] $name,)*
        }
        impl fmt::Display for Reason {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(match self {
                    $($(#[$when])* Self::$name => $text,)*
                })
            }
        }
    };
}

// In the order of their codes in docs/host.md, then those without a code. A recurrence set
// ranks two faults of one status by it. A test of the host API checks it.
reasons! {
    Cursor = "cursor",
    CursorVersion = "cursor format version",
    CursorSchedule = "cursor from another schedule",
    CursorZone = "cursor from another zone or zone version",
    CursorPolicy = "cursor from another policy",
    CursorWindow = "cursor from another window",
    RangeOrPageSize = "range or page size",
    Nanosecond = "nanosecond",
    FractionalInstant = "fractional instant",
    ClockPrecision = "system clock precision",
    ExpectedUtc = "expected UTC",
    DateTimeSyntax = "expected YYYYMMDDTHHMMSS",
    DateSyntax = "expected YYYYMMDD",
    DateOrTime = "date or time",
    LeapSecond = "leap second",
    ZoneIdentity = "zone identity",
    ZoneOffset = "zone offset",
    TransitionOrder = "transition order",
    TransitionSpacing = "closely spaced transitions",
    Tzif = "TZif",
    Tzid = "TZID",
    ContentLine = "content line",
    Property = "property",
    MultipleRules = "multiple RRULEs",
    Parameter = "parameter",
    EmptyParameter = "empty parameter",
    DuplicateParameter = "duplicate parameter",
    ParameterQuotes = "parameter quotes",
    ValueType = "value type",
    DateParameters = "date parameters",
    MixedTimeBases = "mixed time bases",
    DuplicateStart = "duplicate DTSTART",
    MissingStart = "missing DTSTART",
    NonAsciiRule = "non-ASCII RECUR",
    RuleWhitespace = "whitespace in RECUR",
    RulePart = "rule part",
    EmptyRulePart = "empty part",
    DuplicateRulePart = "duplicate part",
    Frequency = "frequency",
    MissingFrequency = "missing FREQ",
    PositiveInteger = "positive integer",
    SelectorSyntax = "selector syntax",
    SelectorRange = "selector range",
    Weekday = "weekday",
    WeekStart = "week start",
    OrdinalSyntax = "ordinal syntax",
    OrdinalRange = "ordinal range",
    ClockSyntax = "clock selector syntax",
    ClockRange = "clock selector range",
    CountWithUntil = "COUNT with UNTIL",
    WeeklyMonthDay = "weekly BYMONTHDAY",
    OrdinalWeekday = "ordinal BYDAY",
    WeekNumberFrequency = "BYWEEKNO requires YEARLY",
    YearDayFrequency = "BYYEARDAY frequency",
    PositionAlone = "BYSETPOS requires another BY part",
    PositionWithoutDate = "BYSETPOS without date selector",
    UntilType = "UNTIL type does not match DTSTART",
    UntilBeforeStart = "UNTIL before DTSTART",
    SubdailyDate = "subdaily DATE",
    ElapsedSelector = "BY part finer than FREQ in elapsed time",
    ElapsedInstant = "DTSTART or UNTIL without a single instant in elapsed time",
    CronPolicy = "EventBridge needs an explicit policy",
    CronBackwardChange = "three-hour backward change",
    CronReboot = "@reboot",
    CronEvery = "@every",
    CronLowercase = "lowercase letters",
    CronFiveFields = "expected five fields",
    CronSixFields = "expected six fields",
    CronSixOrSevenFields = "expected six or seven fields",
    CronExtraFields = "more than seven fields",
    CronPosixItem = "POSIX item",
    CronValueRange = "value out of range",
    CronDescendingRange = "descending range",
    CronDescendingYears = "descending year range",
    CronToken = "token",
    CronLongToken = "long token",
    CronMissingToken = "missing token",
    CronRandomItem = "random item",
    CronMissingRangeEnd = "missing range end",
    CronStepOnValue = "step on a single value",
    CronMissingStep = "missing step",
    CronZeroStep = "zero step",
    CronStep = "step",
    CronStepTooLarge = "step too large",
    CronStepExceedsRange = "step exceeds range",
    CronStepOnName = "step on a name",
    CronStepOnWrap = "step on a wrapping range",
    CronWeekdayStep = "day-of-week step",
    CronTrailingCharacters = "characters after an item",
    CronDollarDay = "$ day of month",
    CronMacro = "macro",
    CronDescriptor = "descriptor",
    CronCharacter = "character",
    CronParenthesis = "cron( without )",
    CronZoneInSchedule = "TZ in schedule",
    CronNumber = "number",
    CronNumberRange = "number out of range",
    CronRange = "range",
    CronWrappingRange = "wrapping range",
    CronMixedRange = "mixed named and numeric range",
    CronHyphens = "too many hyphens",
    CronSlashes = "too many slashes",
    CronStarRange = "* followed by -",
    CronNoItems = "field without items",
    CronEmptyItem = "empty item",
    CronQuestionMark = "? outside a day field",
    CronOneQuestionMark = "one day field must be ?",
    CronBothQuestionMarks = "both day fields are ?",
    CronLongName = "long name",
    CronYearRange = "year outside 1970-2199",
    CronSpecialForm = "L, W or #",
    CronLastWeekday = "LW",
    CronLastOffset = "L-n",
    CronLastOffsetSmall = "L-n outside 1-27",
    CronLastOffsetLarge = "L-n beyond 30",
    CronNearestDay = "nW day",
    CronNearestLarge = "nW beyond 28",
    CronNthWeekday = "nth weekday",
    TemporalRangeStart = "range start outside the field",
    TemporalRangeEnd = "range end outside the field",
    TemporalRangeStep = "range step",
    TemporalComment = "comment too long",
    TemporalZeroInterval = "zero interval",
    TemporalIntervalPhase = "interval phase at or beyond the period",
    CronDottedI = "U+0130 in a name",
    CronFiveToSevenFields = "expected five to seven fields",
    CronComment = "comment too long",
    CronZonePrefix = "zone prefix without fields",
    CronEmptyZone = "empty zone name",
    CronZoneOnEvery = "zone prefix on @every",
    CronZoneConflict = "zone other than the one the prefix names",
    CronEveryWord = "word beginning with @every",
    CronEveryInterval = "@every without an interval",
    CronDuration = "duration",
    CronDurationUnit = "duration unit",
    CronDurationRange = "duration out of range",
    CronFractionalDuration = "fractional duration",
    CronShortInterval = "interval below one second",
    CronIntervalPhase = "phase at or beyond the interval",
    TemporalZoneConflict = "conflicting time zone names",
    DuplicateEnd = "duplicate DTEND",
    DuplicateDuration = "duplicate DURATION",
    EndWithDuration = "DTEND with DURATION",
    EndNotLater = "DTEND not later than DTSTART",
    DurationSyntax = "duration syntax",
    NegativeDuration = "negative duration",
    ZeroLength = "length of zero",
    DateLength = "DATE with a length in hours, minutes or seconds",
    ExistingLength = "plan with a length already",
    #[cfg(feature = "ical")]
    IcalStructure = "BEGIN and END do not nest, or a line outside every calendar",
    #[cfg(feature = "ical")]
    IcalVersion = "VERSION",
    #[cfg(feature = "ical")]
    IcalScale = "CALSCALE",
    IcalRepeated = "repeated property",
    #[cfg(feature = "ical")]
    IcalUid = "UID",
    #[cfg(feature = "ical")]
    IcalSequence = "SEQUENCE",
    #[cfg(feature = "ical")]
    IcalMaster = "two components without RECURRENCE-ID",
    #[cfg(feature = "ical")]
    IcalOffset = "UTC offset of a time zone definition",
    #[cfg(feature = "ical")]
    IcalOnset = "local time of a time zone definition",
    #[cfg(feature = "ical")]
    IcalObservance = "time zone definition without an observance or an onset",
    #[cfg(feature = "ical")]
    IcalConflict = "time zone definitions that contradict each other",
}
