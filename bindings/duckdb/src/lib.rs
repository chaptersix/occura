//! `occura`: occurrences of schedules and calendar files in DuckDB.
//!
//! Every instant is a `TIMESTAMPTZ`. The meaning of each argument and status
//! is in docs/host.md.
mod calendar;
mod columns;
mod due;
mod next;
mod series;
mod spans;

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

    #[derive(Debug, PartialEq, AsDuckDB)]
    #[duckdb(writer)]
    pub struct SpanRow {
        pub key: TimestampTzValue,
        pub start: TimestampTzValue,
        pub end: TimestampTzValue,
    }

    #[derive(Debug, PartialEq, AsDuckDB)]
    #[duckdb(writer)]
    pub struct SpansRow {
        pub items: Option<List<SpanRow>>,
        pub more: Option<bool>,
        pub status: String,
        pub reason: u32,
        pub message: Option<String>,
    }

    /// One event, to-do or journal entry of a calendar file, with what was
    /// asked of it.
    macro_rules! event_row {
        ($name:ident, $value:ident: $type:ty) => {
            #[derive(Debug, PartialEq, AsDuckDB)]
            #[duckdb(writer)]
            pub struct $name {
                pub kind: String,
                pub uid: Option<String>,
                pub method: Option<String>,
                pub line: u64,
                pub fault_line: Option<u64>,
                pub $value: Option<$type>,
                pub more: Option<bool>,
                pub status: String,
                pub reason: u32,
                pub message: Option<String>,
            }
        };
    }
    event_row!(EventSpans, items: List<SpanRow>);
    event_row!(EventDue, items: List<TimestampTzValue>);
    event_row!(EventNext, instant: TimestampTzValue);

    /// A calendar file: its rows, or why it could not be opened.
    macro_rules! file_row {
        ($name:ident, $event:ident) => {
            #[derive(Debug, PartialEq, AsDuckDB)]
            #[duckdb(writer)]
            pub struct $name {
                pub events: Option<List<$event>>,
                pub status: String,
                pub reason: u32,
                pub message: Option<String>,
                pub line: Option<u64>,
            }
        };
    }
    file_row!(CalendarSpans, EventSpans);
    file_row!(CalendarDue, EventDue);
    file_row!(CalendarNext, EventNext);

    #[duckdb_entrypoint_c_api_v2(extension_name = "occura", api_version = "2.0.1")]
    pub fn entrypoint(extension: &Extension) -> Result<()> {
        super::register(extension)
    }
}

fn register(extension: &Extension) -> Result<()> {
    next::register(extension)?;
    due::register(extension)?;
    spans::register(extension)?;
    calendar::register(extension)?;
    series::register(extension)
}
