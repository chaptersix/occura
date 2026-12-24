//! `occura`: next occurrences and windows of schedules in DuckDB.
//!
//! Every instant is a `TIMESTAMPTZ`. The meaning of each argument and status
//! is in docs/host.md, and the findings of this spike in design/duckdb.md.
mod columns;
mod due;
mod next;
mod series;

use duckdb_neo::{Result, extension::Extension};

/// The entrypoint and the derives of the output structs expand to unsafe
/// code. Nothing else in this crate may contain any.
#[allow(unsafe_code)]
mod generated {
    use duckdb_neo::{
        AsDuckDB, Result, duckdb_entrypoint_c_api_v2, extension::Extension, types::List,
        types::TimestampTzValue,
    };

    #[derive(Debug, PartialEq, AsDuckDB)]
    #[duckdb(writer)]
    pub struct NextRow {
        pub instant: Option<TimestampTzValue>,
        pub status: String,
        pub reason: u32,
        pub message: Option<String>,
    }

    #[derive(Debug, PartialEq, AsDuckDB)]
    #[duckdb(writer)]
    pub struct DueRow {
        pub items: Option<List<TimestampTzValue>>,
        pub more: Option<bool>,
        pub status: String,
        pub reason: u32,
        pub message: Option<String>,
    }

    #[duckdb_entrypoint_c_api_v2(extension_name = "occura", api_version = "2.0.1")]
    pub fn entrypoint(extension: &Extension) -> Result<()> {
        super::register(extension)
    }
}

fn register(extension: &Extension) -> Result<()> {
    next::register(extension)?;
    due::register(extension)?;
    series::register(extension)
}
