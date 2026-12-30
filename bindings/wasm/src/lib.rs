//! The host API as a WebAssembly module. docs/wasm.md is its contract.
//!
//! Every export takes and returns plain numbers, so there are no imports and
//! any runtime can load the module. An address is that of a buffer from
//! [`occura_alloc`]. Nearly every call writes a [`Record`](module::Record) at `out` and
//! returns a status.
//!
//! The attribute that names an export is the only unsafe code, because two
//! symbols with one name would clash. The prefix keeps them apart. No address
//! is ever dereferenced, see [`memory`].
#![deny(unsafe_op_in_unsafe_fn)]

pub mod memory;
pub mod module;
pub mod problem;
#[cfg(test)]
mod tests;

use module::{Columns, Cursors, Found, Module, Occurrences, Span};
use std::cell::RefCell;

thread_local! {
    // WebAssembly has one thread here. In a native build, each has a module.
    static MODULE: RefCell<Module> = RefCell::default();
}

fn with<T>(call: impl FnOnce(&mut Module) -> T) -> T {
    // The module calls nothing outside itself, so no call is inside another.
    MODULE.with_borrow_mut(call)
}

/// Define the exports, each with its body over `$module`.
macro_rules! exports {
    ($module:ident: $(
        $(#[$doc:meta])*
        fn $name:ident($($arg:ident: $type:ty),* $(,)?) -> $result:ty $body:block
    )*) => {$(
        $(#[$doc])*
        #[allow(clippy::too_many_arguments)]
        #[unsafe(no_mangle)]
        pub extern "C" fn $name($($arg: $type),*) -> $result {
            with(|$module| $body)
        }
    )*};
}

exports! { m:
    /// [`memory::Memory::alloc`]. Returns the address.
    fn occura_alloc(len: usize) -> usize {
        m.memory.alloc(len)
    }

    /// [`memory::Memory::free`]. Returns a status.
    fn occura_free(address: usize) -> u32 {
        m.memory.free(address).map_or_else(problem::Problem::status, |()| 0)
    }

    /// [`Module::message`].
    fn occura_message(text: usize, room: u32, out: usize) -> u32 {
        m.message(text, room, out)
    }

    /// [`Module::status_message`].
    fn occura_status_message(status: u32, reason: u32, text: usize, room: u32, out: usize) -> u32 {
        m.status_message(status, reason, text, room, out)
    }

    /// [`Module::versions`].
    fn occura_versions(text: usize, room: u32, out: usize) -> u32 {
        m.versions(text, room, out)
    }

    /// [`Module::open`].
    fn occura_open(
        format: usize, format_len: usize,
        text: usize, text_len: usize,
        start: usize, start_len: usize,
        zone: usize, zone_len: usize,
        policy: usize, policy_len: usize,
        length: usize, length_len: usize,
        out: usize,
    ) -> u32 {
        m.open(
            (format, format_len),
            (text, text_len),
            (start, start_len),
            (zone, zone_len),
            (policy, policy_len),
            (length, length_len),
            out,
        )
    }

    /// [`Module::close`].
    fn occura_close(handle: u64) -> u32 {
        m.close(handle)
    }

    /// [`Module::next`].
    fn occura_next(handle: u64, after: i64, effort: u32, out: usize) -> u32 {
        m.next(handle, after, effort, out)
    }

    /// [`Module::previous`].
    fn occura_previous(handle: u64, before: i64, effort: u32, out: usize) -> u32 {
        m.previous(handle, before, effort, out)
    }

    /// [`Module::matches`].
    fn occura_matches(handle: u64, at: i64, effort: u32, out: usize) -> u32 {
        m.matches(handle, at, effort, out)
    }

    /// [`Module::between`].
    fn occura_between(
        handle: u64, start: i64, end: i64, max_items: u32, effort: u32,
        items: usize, room: u32, out: usize,
    ) -> u32 {
        m.between(handle, start..end, max_items, effort, items, room, out)
    }

    /// [`Module::resume`].
    fn occura_resume(
        handle: u64, start: i64, end: i64, last: i64, max_items: u32, effort: u32,
        items: usize, room: u32, out: usize,
    ) -> u32 {
        m.resume(handle, start..end, last, max_items, effort, items, room, out)
    }

    /// [`Module::end_of`].
    fn occura_end_of(handle: u64, start: i64, effort: u32, out: usize) -> u32 {
        m.end_of(handle, start, effort, out)
    }

    /// [`Module::overlapping`].
    fn occura_overlapping(
        handle: u64, start: i64, end: i64, max_items: u32, effort: u32,
        keys: usize, starts: usize, ends: usize, cursor: usize, room: u32, out: usize,
    ) -> u32 {
        let to = Occurrences { key: keys, start: starts, end: ends, room };
        m.overlapping(handle, start..end, None, max_items, effort, to, cursor, out)
    }

    /// [`Module::overlapping`], after a cursor.
    fn occura_resume_overlapping(
        handle: u64, start: i64, end: i64, last_start: i64, last_key: i64,
        max_items: u32, effort: u32,
        keys: usize, starts: usize, ends: usize, cursor: usize, room: u32, out: usize,
    ) -> u32 {
        let to = Occurrences { key: keys, start: starts, end: ends, room };
        let last = Some((last_start, last_key));
        m.overlapping(handle, start..end, last, max_items, effort, to, cursor, out)
    }

    /// [`Module::batch_open`].
    fn occura_batch_open(cells: usize, rows: u32, keep: u32, out: usize) -> u32 {
        m.batch_open(cells, rows, keep != 0, out)
    }

    /// [`Module::batch_row`].
    fn occura_batch_row(handle: u64, row: u32, out: usize) -> u32 {
        m.batch_row(handle, row, out)
    }

    /// [`Module::batch_next`].
    fn occura_batch_next(
        handle: u64, start: u32, end: u32, after: i64, each: usize,
        row_effort: u32, call_effort: u64,
        status: usize, reason: usize, unix: usize,
        out: usize,
    ) -> u32 {
        m.batch_next(
            handle,
            Span { start, end, row_effort, call_effort },
            Cursors { all: after, each },
            Columns { status, reason, last: unix },
            out,
        )
    }

    /// [`Module::batch_pages`] for pairs.
    fn occura_batch_due(
        handle: u64, start: u32, end: u32, from: i64, to: i64, max_items: u32,
        row_effort: u32, call_effort: u64,
        status: usize, reason: usize, more: usize,
        pair_row: usize, pair_unix: usize, room: u32,
        out: usize,
    ) -> u32 {
        m.batch_pages(
            handle,
            Span { start, end, row_effort, call_effort },
            from..to,
            max_items,
            Columns { status, reason, last: more },
            Found { row: pair_row, unix: pair_unix, room },
            None,
            out,
        )
    }

    /// [`Module::batch_pages`] for entries.
    fn occura_batch_spans(
        handle: u64, start: u32, end: u32, from: i64, to: i64, max_items: u32,
        row_effort: u32, call_effort: u64,
        status: usize, reason: usize, more: usize,
        entry_row: usize, entry_key: usize, entry_start: usize, entry_end: usize, room: u32,
        out: usize,
    ) -> u32 {
        m.batch_pages(
            handle,
            Span { start, end, row_effort, call_effort },
            from..to,
            max_items,
            Columns { status, reason, last: more },
            Found { row: entry_row, unix: entry_key, room },
            Some((entry_start, entry_end)),
            out,
        )
    }

    /// [`Module::batch_earliest`].
    fn occura_batch_earliest(
        handle: u64, start: u32, end: u32, after: i64, each: usize,
        row_effort: u32, call_effort: u64,
        status: usize, reason: usize, unix: usize,
        best_row: usize, best_unix: usize, room: u32, len: u32,
        out: usize,
    ) -> u32 {
        m.batch_earliest(
            handle,
            Span { start, end, row_effort, call_effort },
            Cursors { all: after, each },
            Columns { status, reason, last: unix },
            Found { row: best_row, unix: best_unix, room },
            len,
            out,
        )
    }

    /// [`Module::batch_least`].
    fn occura_batch_least(
        handle: u64, start: u32, end: u32, after: i64, each: usize,
        row_effort: u32, call_effort: u64,
        status: usize, reason: usize, unix: usize,
        group: usize, best_row: usize, best_unix: usize, groups: u32,
        out: usize,
    ) -> u32 {
        m.batch_least(
            handle,
            Span { start, end, row_effort, call_effort },
            Cursors { all: after, each },
            Columns { status, reason, last: unix },
            group,
            Found { row: best_row, unix: best_unix, room: groups },
            out,
        )
    }
}

// Also at the end to keep the line numbers above.
#[cfg(feature = "calendar")]
exports! { m:
    /// [`Module::calendar_open`].
    fn occura_calendar_open(
        text: usize, text_len: usize,
        zone: usize, zone_len: usize,
        policy: usize, policy_len: usize,
        zones: usize, zones_len: usize,
        out: usize,
    ) -> u32 {
        let (policy, zones) = ((policy, policy_len), (zones, zones_len));
        m.calendar_open((text, text_len), (zone, zone_len), policy, zones, out)
    }

    /// [`Module::calendar_text`] for the type of the component.
    fn occura_calendar_kind(handle: u64, row: u32, text: usize, room: u32, out: usize) -> u32 {
        m.calendar_text(handle, row, |c, row| c.kind(row), text, room, out)
    }

    /// [`Module::calendar_text`] for the UID.
    fn occura_calendar_uid(handle: u64, row: u32, text: usize, room: u32, out: usize) -> u32 {
        m.calendar_text(handle, row, |c, row| c.uid(row), text, room, out)
    }

    /// [`Module::calendar_text`] for the METHOD.
    fn occura_calendar_method(handle: u64, row: u32, text: usize, room: u32, out: usize) -> u32 {
        m.calendar_text(handle, row, |c, row| c.method(row), text, room, out)
    }

    /// [`Module::calendar_line`] for the first component.
    fn occura_calendar_line(handle: u64, row: u32, out: usize) -> u32 {
        m.calendar_line(handle, row, |c, row| c.line(row), out)
    }

    /// [`Module::calendar_line`] for the fault.
    fn occura_calendar_fault_line(handle: u64, row: u32, out: usize) -> u32 {
        m.calendar_line(handle, row, |c, row| c.fault_line(row), out)
    }

    /// [`Module::calendar_zone_versions`].
    fn occura_calendar_zone_versions(handle: u64, row: u32, text: usize, room: u32, out: usize) -> u32 {
        m.calendar_zone_versions(handle, row, text, room, out)
    }

    /// [`Module::unmatched`].
    fn occura_unmatched(handle: u64, effort: u32, items: usize, room: u32, out: usize) -> u32 {
        m.unmatched(handle, effort, items, room, out)
    }
}

#[cfg(feature = "temporal")]
exports! { m:
    /// [`Module::temporal_open`].
    fn occura_temporal_open(
        cells: usize, calendars: u32, exclusions: u32,
        ranges: usize, range_count: u32,
        intervals: usize, interval_count: u32,
        crons: usize, cron_count: u32,
        bounds: usize, flags: u32,
        zone: usize, zone_len: usize,
        policy: usize, policy_len: usize,
        length: usize, length_len: usize,
        out: usize,
    ) -> u32 {
        let args = module::TemporalArgs {
            cells,
            calendars,
            exclusions,
            ranges,
            range_count,
            intervals,
            interval_count,
            crons,
            cron_count,
            bounds,
            flags,
            zone: (zone, zone_len),
            policy: (policy, policy_len),
            length: (length, length_len),
        };
        m.temporal_open(args, out)
    }
}
