use crate::{Detail, Status, Stop};
use alloc::{string::String, vec::Vec};
use occura::recurrence::cron::Dialect;
use occura::recurrence::{Gap, IanaZone, Overlap, Policy, LITERAL_CLOCK, PRE_TRANSITION};

/// The version of the `occura` crate. A test compares it with its manifest.
const ENGINE: &str = "0.1.0-alpha.1";

/// A text format. Names are stable identifiers for bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Format {
    /// DTSTART, RRULE, RDATE and EXDATE lines, as `Schedule::parse` reads.
    RruleFragment,
    /// The value of an RRULE. Its start is a separate argument.
    RruleValue,
    /// `Dialect::Posix2017`.
    CronPosix2017,
    /// `Dialect::Vixie`.
    CronVixie,
    /// `Dialect::Quartz`.
    CronQuartz,
    /// `Dialect::EventBridge`.
    CronEventBridge,
    /// `Dialect::Kubernetes`.
    CronKubernetes,
    /// `Dialect::Temporal`.
    CronTemporal,
}

impl Format {
    /// Every format.
    pub const ALL: &'static [Self] = &[
        Self::RruleFragment,
        Self::RruleValue,
        Self::CronPosix2017,
        Self::CronVixie,
        Self::CronQuartz,
        Self::CronEventBridge,
        Self::CronKubernetes,
        Self::CronTemporal,
    ];

    /// The stable name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::RruleFragment => "rrule-fragment",
            Self::RruleValue => "rrule-value",
            Self::CronPosix2017 => "cron-posix-2017",
            Self::CronVixie => "cron-vixie",
            Self::CronQuartz => "cron-quartz",
            Self::CronEventBridge => "cron-eventbridge",
            Self::CronKubernetes => "cron-kubernetes",
            Self::CronTemporal => "cron-temporal",
        }
    }

    /// The format with exactly this name.
    ///
    /// # Errors
    ///
    /// [`Status::Unsupported`] with [`Detail::UnknownFormat`].
    pub fn from_name(name: &str) -> Result<Self, Stop> {
        let found = Self::ALL.iter().copied().find(|f| f.name() == name);
        found.ok_or(Stop::new(Status::Unsupported, Detail::UnknownFormat))
    }

    /// The version of the profile that gives the text its meaning. It
    /// changes when the documented meaning of an accepted input changes.
    pub const fn profile(self) -> &'static str {
        match self {
            Self::RruleFragment | Self::RruleValue => "rfc5545-v1",
            Self::CronPosix2017 => "cron-posix-2017-v1",
            Self::CronVixie => "cron-vixie-v1",
            Self::CronQuartz => "cron-quartz-v1",
            Self::CronEventBridge => "cron-eventbridge-v1",
            Self::CronKubernetes => "cron-kubernetes-v1",
            Self::CronTemporal => "cron-temporal-v1",
        }
    }

    pub(crate) const fn dialect(self) -> Option<Dialect> {
        match self {
            Self::RruleFragment | Self::RruleValue => None,
            Self::CronPosix2017 => Some(Dialect::Posix2017),
            Self::CronVixie => Some(Dialect::Vixie),
            Self::CronQuartz => Some(Dialect::Quartz),
            Self::CronEventBridge => Some(Dialect::EventBridge),
            Self::CronKubernetes => Some(Dialect::Kubernetes),
            Self::CronTemporal => Some(Dialect::Temporal),
        }
    }
}

/// A named way to resolve local times at offset changes. Names are stable
/// identifiers for bindings. No policy at all selects the format's default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NamedPolicy {
    /// Gap forward by its length, overlap at the earlier instant (RFC 5545).
    PreTransition,
    /// Skip a gap, take both instants of an overlap.
    LiteralClock,
    /// Skip a gap, take the later instant of an overlap. This is how
    /// docs/cron.md reads the EventBridge Scheduler guide.
    SkipLater,
    /// Report a gap or an overlap as a status.
    Reject,
    /// `PreTransition`, with sub-daily RRULEs stepping in elapsed time.
    PreTransitionElapsed,
    /// `LiteralClock`, with sub-daily RRULEs stepping in elapsed time.
    LiteralClockElapsed,
}

impl NamedPolicy {
    /// Every named policy.
    pub const ALL: &'static [Self] = &[
        Self::PreTransition,
        Self::LiteralClock,
        Self::SkipLater,
        Self::Reject,
        Self::PreTransitionElapsed,
        Self::LiteralClockElapsed,
    ];

    /// The stable name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::PreTransition => "pre-transition",
            Self::LiteralClock => "literal-clock",
            Self::SkipLater => "skip-later",
            Self::Reject => "reject",
            Self::PreTransitionElapsed => "pre-transition-elapsed",
            Self::LiteralClockElapsed => "literal-clock-elapsed",
        }
    }

    /// The policy with exactly this name.
    ///
    /// # Errors
    ///
    /// [`Status::Unsupported`] with [`Detail::UnknownPolicy`].
    pub fn from_name(name: &str) -> Result<Self, Stop> {
        let found = Self::ALL.iter().copied().find(|p| p.name() == name);
        found.ok_or(Stop::new(Status::Unsupported, Detail::UnknownPolicy))
    }

    pub(crate) const fn policy(self) -> Policy {
        match self {
            Self::PreTransition => PRE_TRANSITION,
            Self::LiteralClock => LITERAL_CLOCK,
            Self::SkipLater => Policy {
                gap: Gap::Skip,
                overlap: Overlap::Later,
                ..PRE_TRANSITION
            },
            Self::Reject => Policy {
                gap: Gap::Error,
                overlap: Overlap::Error,
                ..PRE_TRANSITION
            },
            Self::PreTransitionElapsed => PRE_TRANSITION.elapsed(),
            Self::LiteralClockElapsed => LITERAL_CLOCK.elapsed(),
        }
    }
}

/// What the answers of this build depend on.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Versions {
    /// The version of the `occura` crate.
    pub engine: &'static str,
    /// The version of the bundled time zone data, such as `2026f`.
    pub tzdb: String,
    /// Every format with [`Format::profile`].
    pub profiles: Vec<(Format, &'static str)>,
    /// The profile of [`open_temporal_spec`](crate::open_temporal_spec), which
    /// is no text format. Its cron strings have that of `cron-temporal`.
    pub temporal_spec: &'static str,
    /// The profile by which [`open_calendar`](crate::open_calendar) reads a
    /// calendar file, as docs/icalendar.md says. It changes when the documented
    /// reading of a file changes.
    #[cfg(feature = "ical")]
    pub icalendar: &'static str,
}

/// The versions of the engine, the zone data and each profile.
/// Store them beside persisted instants, which another version can move.
pub fn versions() -> Versions {
    // The bundled data always has UTC, which a test checks.
    let zone = IanaZone::load("UTC").ok();
    Versions {
        engine: ENGINE,
        tzdb: zone.map_or_else(String::new, |z| z.as_zone().version().into()),
        profiles: Format::ALL.iter().map(|&f| (f, f.profile())).collect(),
        temporal_spec: "temporal-calendar-v1",
        #[cfg(feature = "ical")]
        icalendar: "icalendar-v1",
    }
}
