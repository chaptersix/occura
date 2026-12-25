//! The Kani harnesses that give no verdict on the nightly runner.
//!
//! Each still runs every night. kani.rs accepts only the cause listed here and
//! reports the harness as not proved. Any other result fails, also a pass.
//! formats.rs compares the list with the harnesses and docs/verification.md,
//! and the nightly workflow fails once a listed issue is closed.

/// Why a harness has no verdict.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)] // formats.rs builds a cause only for the entries of the list
pub enum Cause {
    Memory,
    Time,
}

impl std::fmt::Display for Cause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Cause::Memory => "out of memory",
            Cause::Time => "out of time",
        })
    }
}

#[derive(Clone, Copy)]
pub struct Unproved {
    pub harness: &'static str,
    /// The open issue about it.
    pub issue: u32,
    /// The only result that it may have.
    pub cause: Cause,
    /// What is known to be wrong in the harness itself. It would not pass
    /// with more memory or time.
    pub defect: Option<&'static str>,
}

impl Unproved {
    /// The issue, and the defect if one is known.
    pub fn status(&self) -> String {
        let defect = self
            .defect
            .map(|d| format!(", known defect: {d}"))
            .unwrap_or_default();
        format!("not proved (#{}){defect}", self.issue)
    }
}

pub const UNPROVED: &[Unproved] = &[];
