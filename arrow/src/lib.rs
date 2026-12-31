//! The batch calls of `occura-host` over Arrow arrays, for columnar engines.
//!
//! An [`Evaluator`] takes a column of text for each argument of `open` and
//! gives Arrow arrays. It keeps the time zones that it has loaded, so keep one
//! for all the record batches of a scan. This crate holds no recurrence logic.
//! README.md beside it has the columns.
//!
//! ```
//! use arrow_array::{cast::AsArray, types::TimestampSecondType, StringArray};
//! use occura_arrow::{Cursors, Evaluator, Schedules};
//!
//! let format = StringArray::from(vec!["cron-kubernetes"; 2]);
//! let text = StringArray::from(vec!["30 1 * * *", "0 25 * * *"]);
//! let schedules = Schedules::new(&format, &text)?;
//! let found = Evaluator::new().next(&schedules, Cursors::All(0))?;
//! let next = found.column_by_name("next").unwrap().as_primitive::<TimestampSecondType>();
//! assert_eq!(next.iter().collect::<Vec<_>>(), [Some(5_400), None]);
//! # Ok::<(), occura_arrow::Error>(())
//! ```
#![forbid(unsafe_code)]

mod calendar;
mod columns;
mod evaluate;

pub use calendar::{open_calendar, Calendar};
pub use columns::{Cursors, Error, Schedules};
pub use evaluate::{status_messages, Evaluator};
pub use occura_host::CalendarStop;
