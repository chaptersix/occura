//! `occura_due(format, text, start, end)`: the occurrences of each row in a
//! window, as a list to `unnest`.
use crate::columns::{self, Columns};
use crate::generated::DueRow;
use duckdb_neo::{
    DuckDBType, Result,
    connection::Context,
    data_chunk::VectorCollection,
    enums::FunctionProperty,
    error::Error,
    extension::Extension,
    scalar::{ScalarCallbacks, ScalarFunctionBuilder, ScalarInitCallbacks},
    signature::{FunctionDocumentationBuilder, FunctionParameter, SignatureBuilder},
    types::{List, ListIndex, TimestampTzValue},
    vector::{RowWriter, Unknown, Vector},
};
use occura_host::{Due, Effort, Pairs, Status, ZoneCache};

/// The greatest page that Occura accepts.
const MAX_ITEMS: u32 = 65_536;
/// Room for this many items at a time, or for one row if that is more.
const ROOM: usize = 4_096;

struct Window;

impl ScalarInitCallbacks for Window {
    fn init(&self, _: &Context, _: Option<&()>) -> Result<ZoneCache> {
        Ok(ZoneCache::new())
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Query {
    start: i64,
    end: i64,
    items: u32,
    effort: u32,
}

impl ScalarCallbacks for Window {
    type BindData = ();
    type InitData = ZoneCache;

    fn exec(
        &self,
        _: &Context,
        _: Option<&()>,
        zones: Option<&mut ZoneCache>,
        input: &mut VectorCollection,
        output: Vector<'_, Unknown>,
    ) -> Result<()> {
        let start = input.get_vector_at::<TimestampTzValue>(2)?.reader()?;
        let end = input.get_vector_at::<TimestampTzValue>(3)?.reader()?;
        let effort = input.get_vector_at::<u32>(8)?.reader()?;
        let items = input.get_vector_at::<u32>(9)?.reader()?;
        let query = |i| {
            Some(Query {
                start: columns::ceil(*start.get(i).ok()??),
                end: columns::ceil(*end.get(i).ok()??),
                items: *items.get(i).ok()??,
                effort: *effort.get(i).ok()??,
            })
        };
        let columns = Columns::read(input, 4, |i| query(i).is_some())?;
        let queries: Vec<Query> = columns.row.iter().filter_map(|&i| query(i)).collect();
        let n = queries.len();

        let (mut status, mut reason) = (vec![0; n], vec![0; n]);
        let mut more = vec![false; n];
        // The items of all rows in order, and how many each row has.
        let (mut found, mut count) = (Vec::with_capacity(n), vec![0u64; n]);
        let (mut pair_row, mut pair_unix) = (Vec::new(), Vec::new());
        let zones = zones.ok_or_else(|| Error::internal("occura_due: no state"))?;
        let rows = columns.rows();
        let rows = rows.with_cache(zones);
        let mut from = 0;
        while from < n {
            let mut to = columns::run(from, n, |i| queries[i]);
            let q = queries[from];
            // A greater page has the same status, and would need the room.
            let items = q.items.min(MAX_ITEMS + 1);
            let room = ROOM.max(items as usize);
            pair_row.resize(room, 0);
            pair_unix.resize(room, 0);
            let mut out = Due {
                status: &mut status[from..to],
                reason: &mut reason[from..to],
                more: &mut more[from..to],
            };
            let mut pairs = Pairs {
                row: &mut pair_row[..room],
                unix: &mut pair_unix[..room],
            };
            let effort = Effort {
                row: q.effort,
                call: u64::MAX,
            };
            let (used, rest) = rows
                .due(
                    from..to,
                    q.start..q.end,
                    items,
                    effort,
                    &mut out,
                    &mut pairs,
                )
                .expect("the slices fit");
            to = rest.unwrap_or(to);
            found.extend_from_slice(&pair_unix[..used]);
            for &row in &pair_row[..used] {
                count[row as usize] += 1;
            }
            from = to;
        }
        let mut output = output.cast::<DueRow>()?;
        output.set_size(input.row_count()?)?;
        if let Some(mut children) = output.children_mut() {
            let mut lists = children.get_vector_at_mut::<List<TimestampTzValue>>(0)?;
            lists.set_child_size(found.len())?;
        }
        let mut out = output.row_writer()?;
        for (i, &unix) in found.iter().enumerate() {
            out.items.elements().set(i, &columns::timestamp(unix))?;
        }
        let (mut done, mut item) = (0, 0);
        for (i, &row) in columns.row.iter().enumerate() {
            for skipped in done..row {
                out.set_null(skipped)?;
            }
            done = row + 1;
            if status[i] == Status::Ok.code() {
                out.items.set_entry(row, ListIndex::new(item, count[i]))?;
                out.more.set(row, &more[i])?;
            } else {
                out.items.set_null(row)?;
                out.more.set_null(row)?;
            }
            item += count[i];
            out.status.set(row, columns::status(status[i]))?;
            out.reason.set(row, &reason[i])?;
            let text = columns::message(status[i], reason[i]);
            out.message.set_option(row, text.as_deref())?;
            out.set_valid(row)?;
        }
        for skipped in done..out.len() {
            out.set_null(skipped)?;
        }
        Ok(())
    }
}

pub fn register(extension: &Extension) -> Result<()> {
    let signature = SignatureBuilder::new()
        .param(FunctionParameter::new::<String>("format"))
        .param(FunctionParameter::new::<String>("schedule"))
        .param(FunctionParameter::new::<TimestampTzValue>("window_start"))
        .param(FunctionParameter::new::<TimestampTzValue>("window_end"));
    let docs = FunctionDocumentationBuilder::new()
        .description("The first occurrences in [window_start, window_end), with a status.")
        .add_example(
            "",
            "unnest(occura_due('cron-kubernetes', '0 9 * * *', now(), now() + INTERVAL 7 DAY).items)",
        )
        .add_category("occura");
    let signature = columns::options(signature)
        .param(FunctionParameter::with_default("max_items", 1_000u32))
        .return_type(DueRow::logical_type(extension)?)
        .documentation(docs);
    ScalarFunctionBuilder::new("occura_due", signature, Window)
        .with_init()
        .set_property(FunctionProperty::HasSpecialNullHandling(true))
        .register(extension)
}
