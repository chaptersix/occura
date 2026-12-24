//! Every way in which a call has no value.
use core::fmt;
use occura_host::{Detail, Status, Stop};

/// The statuses that only this binding has. The host API leaves these
/// conditions to bindings, and its own numbers stay far below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Own {
    /// The handle is closed, was never open or is of the other kind.
    ClosedHandle = 1000,
    /// A range is not within one live buffer from `occura_alloc`.
    BadBuffer = 1001,
    /// The answer does not fit. The count says how much room it needs.
    BufferTooSmall = 1002,
    /// Text is not UTF-8.
    InvalidUtf8 = 1003,
}

impl Own {
    /// Every one of them.
    pub const ALL: [Self; 4] = [
        Self::ClosedHandle,
        Self::BadBuffer,
        Self::BufferTooSmall,
        Self::InvalidUtf8,
    ];

    /// A stable name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::ClosedHandle => "closed-handle",
            Self::BadBuffer => "bad-buffer",
            Self::BufferTooSmall => "buffer-too-small",
            Self::InvalidUtf8 => "invalid-utf8",
        }
    }
}

/// A status other than `ok`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// From the host API.
    Host(Status, Detail),
    /// From this binding.
    Own(Own),
}

impl Problem {
    /// The number of the status.
    pub const fn status(self) -> u32 {
        match self {
            Self::Host(status, _) => status.code(),
            Self::Own(own) => own as u32,
        }
    }

    /// The number of the reason.
    pub fn reason(self) -> u32 {
        match self {
            Self::Host(_, detail) => detail.code(),
            Self::Own(_) => 0,
        }
    }
}

impl From<Stop> for Problem {
    fn from(stop: Stop) -> Self {
        Self::Host(stop.status, stop.detail)
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Host(status, Detail::None) => f.write_str(status.name()),
            Self::Host(status, detail) => write!(f, "{}: {detail}", status.name()),
            Self::Own(own) => f.write_str(own.name()),
        }
    }
}
