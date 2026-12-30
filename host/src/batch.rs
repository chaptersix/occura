//! Many schedules in one call. The contract is in docs/host.md.
//!
//! [`Rows`] holds the caller's columns and [`Batch`] the schedules opened from
//! them. Both answer the same calls. `Rows` does so through a short-lived
//! `Batch` for each chunk of rows, and so does [`CachedRows`], which keeps the
//! zones in the caller's [`ZoneCache`]. [`Rows::until`] and [`Batch::until`]
//! make calls that can be cancelled.
mod cache;
mod call;
mod columns;
mod open;
#[cfg(test)]
mod tests;

pub use cache::{CachedRows, ZoneCache};
pub use call::Until;
pub use columns::{After, Answers, Due, Earliest, Effort, Entries, Groups, Pairs, Rows, NO_ROW};
pub use open::Batch;
