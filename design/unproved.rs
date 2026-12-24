//! The Kani harnesses that give no verdict on the nightly runner.
//!
//! Each still runs every night. kani.rs accepts only the cause listed here and
//! reports the harness as not proved. Any other result fails, also a pass.
//! formats.rs compares the list with the harnesses and docs/verification.md,
//! and the nightly workflow fails once a listed issue is closed.

/// Why a harness has no verdict.
#[derive(Clone, Copy, Debug, PartialEq)]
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
}

const fn entry(harness: &'static str, issue: u32, cause: Cause) -> Unproved {
    Unproved {
        harness,
        issue,
        cause,
    }
}

pub const UNPROVED: &[Unproved] = &[
    entry("compile_minute", 76, Cause::Memory),
    entry("compile_filtered", 76, Cause::Memory),
    entry("civil_compile", 76, Cause::Memory),
    entry("page_filtered", 77, Cause::Memory),
    entry("secondly_product", 78, Cause::Time),
];
