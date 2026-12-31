//! `occura_calendar(content, start, end)` and its `_due` and `_next` forms:
//! a calendar file, one entry per event, to-do and journal entry. One scalar
//! per file, so that it works over a table of files.
use crate::columns;
use crate::generated::{
    CalendarDue, CalendarNext, CalendarSpans, EventDue, EventNext, EventSpans, SpanRow,
};
use duckdb_neo::{
    DuckDBType, Result,
    connection::Context,
    data_chunk::VectorCollection,
    enums::FunctionProperty,
    extension::Extension,
    scalar::{ScalarCallbacks, ScalarFunctionBuilder},
    signature::{FunctionDocumentationBuilder, FunctionParameter, SignatureBuilder},
    types::{BlobValue, List, ListIndex, TimestampTzValue},
    vector::{RowWriter, Unknown, Vector},
};
use occura_host::{
    After, Answers, Calendar, CalendarStop, Due, Effort, Entries, NamedPolicy, Pairs, Status,
    ZoneSource, open_calendar,
};

/// The greatest page that Occura accepts.
const MAX_ITEMS: u32 = 65_536;
/// Room for this many items at a time, or for one row if that is more.
const ROOM: usize = 4_096;

#[derive(Clone, Copy)]
enum Call {
    Spans,
    Due,
    Next,
}

/// What a file is asked.
#[derive(Clone, Copy)]
struct Query {
    /// The window, or the cursor in `start`.
    start: i64,
    end: i64,
    items: u32,
    effort: u32,
}

/// The answer for one entry of a file.
struct Event {
    status: u32,
    reason: u32,
    more: bool,
    /// Its occurrences in `File::found`.
    from: usize,
    len: usize,
}

struct File {
    calendar: Calendar,
    events: Vec<Event>,
    /// Key, start and end of an occurrence; only the start for `due` and `next`.
    found: Vec<[i64; 3]>,
}

fn ask(calendar: Calendar, call: Call, q: Query) -> File {
    let batch = calendar.batch();
    let n = batch.len();
    let (mut status, mut reason) = (vec![0; n], vec![0; n]);
    let mut more = vec![false; n];
    let (mut found, mut count) = (Vec::new(), vec![0usize; n]);
    let effort = Effort {
        row: q.effort,
        call: u64::MAX,
    };
    // A greater page has the same status, and would need the room.
    let items = q.items.min(MAX_ITEMS + 1);
    let room = ROOM.max(items as usize);
    let (mut row, mut key) = (vec![0; room], vec![0; room]);
    let (mut start, mut end) = (vec![0; room], vec![0; room]);
    let mut from = 0;
    while from < n {
        let range = from..n;
        let window = q.start..q.end;
        let resume = match call {
            Call::Next => {
                let mut unix = vec![0; n - from];
                let mut out = Answers {
                    status: &mut status[from..],
                    reason: &mut reason[from..],
                    unix: &mut unix,
                };
                let resume = batch.next(range, After::All(q.start), effort, &mut out);
                for (i, &t) in unix.iter().enumerate() {
                    if status[from + i] == Status::Ok.code() {
                        found.push([t; 3]);
                        count[from + i] = 1;
                    }
                }
                resume.expect("the slices fit")
            }
            Call::Due | Call::Spans => {
                let mut out = Due {
                    status: &mut status[from..],
                    reason: &mut reason[from..],
                    more: &mut more[from..],
                };
                let used = if let Call::Due = call {
                    let mut pairs = Pairs {
                        row: &mut row,
                        unix: &mut start,
                    };
                    let (used, resume) = batch
                        .due(range, window, items, effort, &mut out, &mut pairs)
                        .expect("the slices fit");
                    found.extend(start[..used].iter().map(|&t| [t; 3]));
                    (used, resume)
                } else {
                    let mut entries = Entries {
                        row: &mut row,
                        key: &mut key,
                        start: &mut start,
                        end: &mut end,
                    };
                    let (used, resume) = batch
                        .spans(range, window, items, effort, &mut out, &mut entries)
                        .expect("the slices fit");
                    found.extend((0..used).map(|i| [key[i], start[i], end[i]]));
                    (used, resume)
                };
                for &r in &row[..used.0] {
                    count[r as usize] += 1;
                }
                used.1
            }
        };
        from = resume.unwrap_or(n);
    }
    let mut at = 0;
    let events = (0..n)
        .map(|i| {
            let event = Event {
                status: status[i],
                reason: reason[i],
                more: more[i],
                from: at,
                len: count[i],
            };
            at += count[i];
            event
        })
        .collect();
    File {
        calendar,
        events,
        found,
    }
}

struct Calls(Call);

/// The rows of a chunk: SQL NULL, a file that could not be opened, or one with
/// its answers.
type Files = Vec<Option<std::result::Result<File, CalendarStop>>>;

impl Calls {
    /// The number of arguments before the options.
    fn required(&self) -> usize {
        match self.0 {
            Call::Next => 2,
            _ => 3,
        }
    }

    fn read(&self, input: &mut VectorCollection) -> Result<Files> {
        let n = input.row_count()?;
        let first = self.required();
        let content = input.get_vector_at::<BlobValue>(0)?.reader()?;
        let start = input.get_vector_at::<TimestampTzValue>(1)?.reader()?;
        let end = match self.0 {
            Call::Next => None,
            _ => Some(input.get_vector_at::<TimestampTzValue>(2)?.reader()?),
        };
        let text = |i| input.get_vector_at::<String>(i)?.reader();
        let (zone, policy, zones) = (text(first)?, text(first + 1)?, text(first + 2)?);
        let effort = input.get_vector_at::<u32>(first + 3)?.reader()?;
        let items = match self.0 {
            Call::Next => None,
            _ => Some(input.get_vector_at::<u32>(first + 4)?.reader()?),
        };
        let mut files = Files::with_capacity(n);
        for i in 0..n {
            let query = || -> Result<Option<Query>> {
                let (start, end) = match (start.get(i)?, &end) {
                    (Some(t), None) => (columns::floor(*t), 0),
                    (Some(t), Some(end)) => match end.get(i)? {
                        Some(e) => (columns::ceil(*t), columns::ceil(*e)),
                        None => return Ok(None),
                    },
                    (None, _) => return Ok(None),
                };
                let items = match &items {
                    Some(items) => items.get(i)?.copied(),
                    None => Some(1),
                };
                Ok(match (effort.get(i)?, items) {
                    (Some(&effort), Some(items)) => Some(Query {
                        start,
                        end,
                        items,
                        effort,
                    }),
                    _ => None,
                })
            };
            let (Some(content), Some(query)) = (content.get(i)?, query()?) else {
                files.push(None);
                continue;
            };
            let (zone, policy, zones) = (zone.get(i)?, policy.get(i)?, zones.get(i)?);
            let opened = || {
                let policy = policy.map(NamedPolicy::from_name).transpose()?;
                let zones = zones.map(ZoneSource::from_name).transpose()?;
                open_calendar(content, zone, policy, zones)
            };
            files.push(Some(opened().map(|c| ask(c, self.0, query))));
        }
        Ok(files)
    }
}

/// Write the files of a chunk. The three calls differ only in the type of the
/// value of an entry, which `$value` writes, and the elements it needs.
macro_rules! write_files {
    (
        $files:expr, $output:expr, $type:ty, $event:ty,
        |$rows:ident, $total:ident| $size:block,
        |$entry:ident, $at:ident, $ok:ident, $found:ident, $item:ident| $value:block
    ) => {{
        let mut output = $output.cast::<$type>()?;
        output.set_size($files.len())?;
        let opened = || $files.iter().flatten().filter_map(|f| f.as_ref().ok());
        if let Some(mut file) = output.children_mut() {
            let mut $rows = file.get_vector_at_mut::<List<$event>>(0)?;
            $rows.set_child_size(opened().map(|f| f.events.len()).sum())?;
            let $total: usize = opened().map(|f| f.found.len()).sum();
            $size
        }
        let mut out = output.row_writer()?;
        let (mut $at, mut $item) = (0, 0);
        for (i, file) in $files.iter().enumerate() {
            let Some(file) = file else {
                out.set_null(i)?;
                continue;
            };
            match file {
                Err(fault) => {
                    let (status, reason) = (fault.stop.status.code(), fault.stop.detail.code());
                    out.events.set_null(i)?;
                    out.status.set(i, columns::status(status))?;
                    out.reason.set(i, &reason)?;
                    let text = fault.to_string();
                    out.message.set_option(i, Some(text.as_str()))?;
                    out.line
                        .set_option(i, fault.line.map(|l| l as u64).as_ref())?;
                }
                Ok(file) => {
                    out.events
                        .set_entry(i, ListIndex::new($at as u64, file.events.len() as u64))?;
                    out.status.set(i, columns::status(Status::Ok.code()))?;
                    out.reason.set(i, &0)?;
                    out.message.set_null(i)?;
                    out.line.set_null(i)?;
                    for (row, event) in file.events.iter().enumerate() {
                        let calendar = &file.calendar;
                        let $ok = event.status == Status::Ok.code();
                        let $entry = out.events.elements();
                        $entry.kind.set($at, calendar.kind(row).unwrap_or(""))?;
                        $entry.uid.set_option($at, calendar.uid(row))?;
                        $entry.method.set_option($at, calendar.method(row))?;
                        let line = calendar.line(row).unwrap_or(0) as u64;
                        $entry.line.set($at, &line)?;
                        let fault = calendar.fault_line(row).map(|l| l as u64);
                        $entry.fault_line.set_option($at, fault.as_ref())?;
                        $entry.status.set($at, columns::status(event.status))?;
                        $entry.reason.set($at, &event.reason)?;
                        let text = columns::message(event.status, event.reason);
                        $entry.message.set_option($at, text.as_deref())?;
                        $entry.more.set_option($at, $ok.then_some(&event.more))?;
                        let $found = &file.found[event.from..event.from + event.len];
                        $value
                        $entry.set_valid($at)?;
                        $item += $found.len();
                        $at += 1;
                    }
                }
            }
            out.set_valid(i)?;
        }
    }};
}

/// Write a list of items: its entry here, and its elements after those of the
/// entries before it.
macro_rules! items {
    ($entry:ident, $at:ident, $ok:ident, $found:ident, $item:ident, $element:expr) => {
        for (j, &occurrence) in $found.iter().enumerate() {
            #[allow(clippy::redundant_closure_call)]
            let element = $element(occurrence);
            $entry.items.elements().set($item + j, &element)?;
        }
        if $ok {
            let list = ListIndex::new($item as u64, $found.len() as u64);
            $entry.items.set_entry($at, list)?;
        } else {
            $entry.items.set_null($at)?;
        }
    };
}

/// Size the list of items inside the list of entries.
macro_rules! size_items {
    ($rows:ident, $total:ident, $event:ty, $element:ty) => {
        if let Some(mut list) = $rows.children_mut() {
            let mut entry = list.get_vector_at_mut::<$event>(0)?;
            if let Some(mut fields) = entry.children_mut() {
                // `items` is the sixth field of an entry.
                let mut items = fields.get_vector_at_mut::<List<$element>>(5)?;
                items.set_child_size($total)?;
            }
        }
    };
}

fn span([key, start, end]: [i64; 3]) -> SpanRow {
    SpanRow {
        key: columns::timestamp(key),
        start: columns::timestamp(start),
        end: columns::timestamp(end),
    }
}

impl ScalarCallbacks for Calls {
    type BindData = ();
    type InitData = ();

    fn exec(
        &self,
        _: &Context,
        _: Option<&()>,
        _: Option<&mut ()>,
        input: &mut VectorCollection,
        output: Vector<'_, Unknown>,
    ) -> Result<()> {
        let files = self.read(input)?;
        match self.0 {
            Call::Spans => write_files!(
                files,
                output,
                CalendarSpans,
                EventSpans,
                |rows, total| {
                    size_items!(rows, total, EventSpans, SpanRow);
                },
                |entry, at, ok, found, item| {
                    items!(entry, at, ok, found, item, span);
                }
            ),
            Call::Due => write_files!(
                files,
                output,
                CalendarDue,
                EventDue,
                |rows, total| {
                    size_items!(rows, total, EventDue, TimestampTzValue);
                },
                |entry, at, ok, found, item| {
                    let due = |[t, ..]: [i64; 3]| columns::timestamp(t);
                    items!(entry, at, ok, found, item, due);
                }
            ),
            #[allow(unused_assignments, unused_variables)]
            Call::Next => write_files!(
                files,
                output,
                CalendarNext,
                EventNext,
                |rows, _total| {},
                |entry, at, _ok, found, item| {
                    let next = found.first().map(|&[t, ..]| columns::timestamp(t));
                    entry.instant.set_option(at, next.as_ref())?;
                }
            ),
        }
        Ok(())
    }
}

pub fn register(extension: &Extension) -> Result<()> {
    let text = |n| FunctionParameter::new::<String>(n).default_value(None::<String>);
    for (name, call) in [
        ("occura_calendar", Call::Spans),
        ("occura_calendar_due", Call::Due),
        ("occura_calendar_next", Call::Next),
    ] {
        let calls = Calls(call);
        let mut signature = SignatureBuilder::new()
            .param(FunctionParameter::new::<BlobValue>("content"))
            .param(FunctionParameter::new::<TimestampTzValue>(match call {
                Call::Next => "after",
                _ => "window_start",
            }));
        if calls.required() == 3 {
            signature = signature.param(FunctionParameter::new::<TimestampTzValue>("window_end"));
        }
        signature = signature
            .param(text("zone"))
            .param(text("policy"))
            .param(text("zones"))
            .param(FunctionParameter::with_default("effort", columns::EFFORT));
        let (returns, description) = match call {
            Call::Spans => (
                CalendarSpans::logical_type(extension)?,
                "The occurrences of each entry of a calendar file that overlap a window.",
            ),
            Call::Due => (
                CalendarDue::logical_type(extension)?,
                "The occurrences of each entry of a calendar file that start in a window.",
            ),
            Call::Next => (
                CalendarNext::logical_type(extension)?,
                "The first occurrence of each entry of a calendar file after an instant.",
            ),
        };
        if calls.required() == 3 {
            signature = signature.param(FunctionParameter::with_default("max_items", 1_000u32));
        }
        let docs = FunctionDocumentationBuilder::new()
            .description(description)
            .add_category("occura");
        let signature = signature.return_type(returns).documentation(docs);
        ScalarFunctionBuilder::new(name, signature, calls)
            .set_property(FunctionProperty::HasSpecialNullHandling(true))
            .register(extension)?;
    }
    Ok(())
}
