//! One entry point for every text format, with flat status codes.
//!
//! This crate is the layer that bindings to other languages share. It holds
//! no recurrence logic: it dispatches to `occura` and translates the result.
//! The contract and the code tables are in docs/host.md.
//!
//! ```
//! use occura_host::{open, Format, Status};
//!
//! let zone = Some("America/New_York");
//! let daily = open(Format::CronKubernetes, "30 1 * * *", None, zone, None, None)?;
//! // 2025-11-02 01:30 occurs twice, at 05:30 and 06:30 UTC.
//! assert_eq!(daily.next(1_762_056_000, 1_000), Ok(1_762_061_400));
//! assert_eq!(daily.next(1_762_061_400, 1_000), Ok(1_762_065_000));
//! let stop = daily.next(1_762_061_400, 0).unwrap_err();
//! assert_eq!(stop.status, Status::BudgetExceeded);
//! # Ok::<(), occura_host::Stop>(())
//! ```
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod batch;
#[cfg(feature = "ical")]
mod calendar;
mod format;
mod handle;
mod status;
mod temporal;

pub use batch::{
    After, Answers, Batch, CachedRows, Due, Earliest, Effort, Entries, Groups, Pairs, Rows, Until,
    ZoneCache, NO_ROW,
};
#[cfg(feature = "ical")]
pub use calendar::{open_calendar, Calendar, CalendarStop, ZoneSource};
pub use format::{versions, Format, NamedPolicy, Versions};
pub use handle::{open, Handle, Occurrence, Page, Spans};
pub use status::{status_message, Detail, Status, Stop};
pub use temporal::{open_temporal_spec, TemporalCalendar, TemporalSpec};
