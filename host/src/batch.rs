//! Many schedules in one call. The contract is in docs/host.md.
//!
//! [`Rows`] holds the caller's columns and [`Batch`] the schedules opened from
//! them. Both answer the same calls. `Rows` does so through a short-lived
//! `Batch` for each chunk of rows.
mod call;
mod columns;
mod open;
#[cfg(test)]
mod tests;

pub use columns::{After, Answers, Due, Earliest, Effort, Entries, Groups, Pairs, Rows, NO_ROW};
pub use open::Batch;
