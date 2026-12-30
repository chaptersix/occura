//! The calls, over the state of one module. `lib.rs` exports them.
use crate::memory::{Field, Memory};
use crate::problem::{Own, Problem};
use core::fmt::Write;
use occura_host::{
    After, Answers, Batch, Detail, Due, Earliest, Effort, Entries, Format, Groups, Handle,
    NamedPolicy, Page, Pairs, Rows, Status, Stop, ZoneCache, NO_ROW,
};
use std::{collections::BTreeMap, ops::Range, rc::Rc};

/// `NO_ROW` in a column of 32-bit rows.
const NO_ROW_32: u32 = u32::MAX;

/// What a handle stands for.
#[derive(Debug)]
enum Object {
    Schedule(Box<Handle>),
    /// A row that did open, of a batch that this keeps alive.
    Row(Rc<Held>, usize),
    Batch(Rc<Held>),
    /// The text of a batch, which each call opens again.
    Rows(OwnedRows),
}

/// The answer of any call, which has room for the fields of all of them.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    /// An instant, a truth value, a handle or a row.
    pub value: i64,
    /// The reason code.
    pub reason: u32,
    /// The items or bytes that were written.
    pub count: u32,
    /// 1 if `value` is where to continue.
    pub more: u32,
}

impl Record {
    /// Its size in memory, with four unused bytes at the end.
    pub const SIZE: usize = 24;

    fn value(value: i64) -> Self {
        Self {
            value,
            ..Self::default()
        }
    }

    fn resume(count: usize, row: Option<usize>) -> Self {
        Self {
            value: row.map_or(0, |row| row as i64),
            count: count as u32,
            more: row.is_some().into(),
            ..Self::default()
        }
    }
}

/// Everything that lasts from one call to the next.
#[derive(Debug, Default)]
pub struct Module {
    /// The buffers of the caller.
    pub memory: Memory,
    objects: BTreeMap<u64, Object>,
    /// The last handle given out. They are never reused, and 64 bits do not
    /// run out.
    last: u64,
    problem: Option<Problem>,
    /// The zones of the batches that keep their text, between calls.
    zones: ZoneCache,
}

/// The address and length of a string.
pub type Text = (usize, usize);

/// The rows of a batch call and its limits.
#[derive(Debug, Clone, Copy)]
pub struct Span {
    /// The first row.
    pub start: u32,
    /// The row after the last.
    pub end: u32,
    /// The limit of each row.
    pub row_effort: u32,
    /// The limit of the call.
    pub call_effort: u64,
}

impl Span {
    fn range(self) -> Range<usize> {
        self.start as usize..self.end as usize
    }
    fn effort(self) -> Effort {
        Effort {
            row: self.row_effort,
            call: self.call_effort,
        }
    }
}

/// The cursors of a batch call: a column, or one value if its address is 0.
#[derive(Debug, Clone, Copy)]
pub struct Cursors {
    /// For every row.
    pub all: i64,
    /// The address of the column.
    pub each: usize,
}

/// The addresses of the columns with an entry per row.
#[derive(Debug, Clone, Copy)]
pub struct Columns {
    /// `u32`.
    pub status: usize,
    /// `u32`.
    pub reason: usize,
    /// `i64`, or `u8` for `due` and `spans`.
    pub last: usize,
}

/// The addresses of a column of rows and one of instants, and their length.
#[derive(Debug, Clone, Copy)]
pub struct Found {
    /// `u32`.
    pub row: usize,
    /// `i64`.
    pub unix: usize,
    /// How many each column holds.
    pub room: u32,
}

/// The addresses of the three `i64` columns of occurrences, and their length.
#[derive(Debug, Clone, Copy)]
pub struct Occurrences {
    /// What names each occurrence in its schedule.
    pub key: usize,
    /// The starts.
    pub start: usize,
    /// The ends, which are exclusive.
    pub end: usize,
    /// How many each column holds.
    pub room: u32,
}

/// Evaluate `$body` with the batch of either kind.
macro_rules! with_batch {
    ($module:ident, $handle:expr, $batch:ident => $body:expr) => {
        match $module.objects.get(&$handle) {
            Some(Object::Batch($batch)) => $body,
            Some(Object::Rows(rows)) => {
                let view = rows.view();
                let rows = view.rows()?;
                let $batch = rows.with_cache(&mut $module.zones);
                $body
            }
            _ => return Err(Problem::Own(Own::ClosedHandle)),
        }
    };
}

impl Module {
    /// Run a call and write its record. Nothing happens without room for it.
    fn call(
        &mut self,
        out: usize,
        call: impl FnOnce(&mut Self) -> Result<Record, (Problem, Record)>,
    ) -> u32 {
        if let Err(problem) = self.memory.check::<u8>(out, Record::SIZE) {
            self.problem = Some(problem);
            return problem.status();
        }
        let (record, problem) = match call(self) {
            Ok(record) => (record, None),
            Err((problem, record)) => (record, Some(problem)),
        };
        self.problem = problem;
        let reason = problem.map_or(0, Problem::reason);
        // The room was checked, and no call frees a buffer.
        let _ = self.memory.store(out, &[record.value]);
        let _ = self
            .memory
            .store(out + 8, &[reason, record.count, record.more, 0]);
        problem.map_or(0, Problem::status)
    }

    /// [`Module::call`] for the calls that say nothing beside a problem.
    fn simple(
        &mut self,
        out: usize,
        call: impl FnOnce(&mut Self) -> Result<Record, Problem>,
    ) -> u32 {
        self.call(out, |m| call(m).map_err(|p| (p, Record::default())))
    }

    fn insert(&mut self, object: Object) -> Record {
        self.last += 1;
        self.objects.insert(self.last, object);
        Record::value(self.last as i64)
    }

    fn text(&self, (address, len): Text) -> Result<&str, Problem> {
        if address == 0 {
            return Err(Problem::Own(Own::BadBuffer));
        }
        let bytes = self.memory.read(address, len)?;
        std::str::from_utf8(bytes).map_err(|_| Problem::Own(Own::InvalidUtf8))
    }

    /// Text that is absent if both its address and length are 0.
    fn optional(&self, text: Text) -> Result<Option<&str>, Problem> {
        if text == (0, 0) {
            return Ok(None);
        }
        self.text(text).map(Some)
    }

    /// Open one schedule. The value is its handle.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        &mut self,
        format: Text,
        text: Text,
        start: Text,
        zone: Text,
        policy: Text,
        length: Text,
        out: usize,
    ) -> u32 {
        self.simple(out, |m| {
            let handle = open_names(
                m.text(format)?,
                m.text(text)?,
                m.optional(start)?,
                m.optional(zone)?,
                m.optional(policy)?,
                m.optional(length)?,
            )?;
            Ok(m.insert(Object::Schedule(Box::new(handle))))
        })
    }

    /// Close a handle of any kind.
    pub fn close(&mut self, handle: u64) -> u32 {
        self.problem = match self.objects.remove(&handle) {
            Some(_) => None,
            None => Some(Problem::Own(Own::ClosedHandle)),
        };
        self.problem.map_or(0, Problem::status)
    }

    fn schedule(&self, handle: u64) -> Result<&Handle, Problem> {
        match self.objects.get(&handle) {
            Some(Object::Schedule(schedule)) => Ok(schedule),
            Some(Object::Row(batch, row)) => row_of(batch, *row),
            _ => Err(Problem::Own(Own::ClosedHandle)),
        }
    }

    /// The least occurrence after an instant.
    pub fn next(&mut self, handle: u64, after: i64, effort: u32, out: usize) -> u32 {
        self.simple(out, |m| {
            Ok(Record::value(m.schedule(handle)?.next(after, effort)?))
        })
    }

    /// The greatest occurrence before an instant, for the cron formats.
    pub fn previous(&mut self, handle: u64, before: i64, effort: u32, out: usize) -> u32 {
        self.simple(out, |m| {
            Ok(Record::value(m.schedule(handle)?.previous(before, effort)?))
        })
    }

    /// Whether an instant is an occurrence.
    pub fn matches(&mut self, handle: u64, at: i64, effort: u32, out: usize) -> u32 {
        self.simple(out, |m| {
            let answer = m.schedule(handle)?.matches(at, effort)?;
            Ok(Record::value(answer.into()))
        })
    }

    /// A page, written to `room` instants at `items`.
    fn page(
        &mut self,
        handle: u64,
        items: usize,
        room: u32,
        out: usize,
        page: impl FnOnce(&Handle) -> Result<Page, Stop>,
    ) -> u32 {
        self.call(out, |m| {
            let plain = |problem| (problem, Record::default());
            m.memory.check::<i64>(items, room as usize).map_err(plain)?;
            let page = m
                .schedule(handle)
                .and_then(|h| Ok(page(h)?))
                .map_err(plain)?;
            let mut record = Record {
                count: page.items.len() as u32,
                ..Record::default()
            };
            if record.count > room {
                return Err((Problem::Own(Own::BufferTooSmall), record));
            }
            m.memory.store(items, &page.items).map_err(plain)?;
            record.value = page.more.unwrap_or(0);
            record.more = page.more.is_some().into();
            Ok(record)
        })
    }

    /// The first occurrences of a window.
    #[allow(clippy::too_many_arguments)]
    pub fn between(
        &mut self,
        handle: u64,
        window: Range<i64>,
        max_items: u32,
        effort: u32,
        items: usize,
        room: u32,
        out: usize,
    ) -> u32 {
        self.page(handle, items, room, out, |h| {
            h.between(window.start, window.end, max_items, effort)
        })
    }

    /// The occurrences of a window after a cursor.
    #[allow(clippy::too_many_arguments)]
    pub fn resume(
        &mut self,
        handle: u64,
        window: Range<i64>,
        last: i64,
        max_items: u32,
        effort: u32,
        items: usize,
        room: u32,
        out: usize,
    ) -> u32 {
        self.page(handle, items, room, out, |h| {
            h.resume(window.start, window.end, last, max_items, effort)
        })
    }

    /// The end of the occurrence at an instant. The count is 0 if none
    /// starts there, and else 1 with the end as the value.
    pub fn end_of(&mut self, handle: u64, start: i64, effort: u32, out: usize) -> u32 {
        self.simple(out, |m| {
            let end = m.schedule(handle)?.end_of(start, effort)?;
            Ok(Record {
                value: end.unwrap_or(0),
                count: end.is_some().into(),
                ..Record::default()
            })
        })
    }

    fn check_occurrences(&self, to: Occurrences) -> Result<(), Problem> {
        for column in [to.key, to.start, to.end] {
            self.memory.check::<i64>(column, to.room as usize)?;
        }
        Ok(())
    }

    /// A page of the occurrences that overlap a window, written to `to`: the
    /// first one, or the one after `last`, the start and the key of an
    /// occurrence. With more, those of the cursor go to the two `i64` at
    /// `cursor`.
    #[allow(clippy::too_many_arguments)]
    pub fn overlapping(
        &mut self,
        handle: u64,
        window: Range<i64>,
        last: Option<(i64, i64)>,
        max_items: u32,
        effort: u32,
        to: Occurrences,
        cursor: usize,
        out: usize,
    ) -> u32 {
        self.call(out, |m| {
            let plain = |problem| (problem, Record::default());
            m.check_occurrences(to).map_err(plain)?;
            m.memory.check::<i64>(cursor, 2).map_err(plain)?;
            let Range { start, end } = window;
            let page = m.schedule(handle).and_then(|h| {
                Ok(match last {
                    None => h.overlapping(start, end, max_items, effort),
                    Some((s, k)) => h.resume_overlapping(start, end, s, k, max_items, effort),
                }?)
            });
            let page = page.map_err(plain)?;
            let mut record = Record {
                count: page.items.len() as u32,
                ..Record::default()
            };
            if record.count > to.room {
                return Err((Problem::Own(Own::BufferTooSmall), record));
            }
            for (at, item) in (0..).step_by(8).zip(&page.items) {
                m.memory.store(to.key + at, &[item.key]).map_err(plain)?;
                m.memory
                    .store(to.start + at, &[item.start])
                    .map_err(plain)?;
                m.memory.store(to.end + at, &[item.end]).map_err(plain)?;
            }
            if let Some((start, key)) = page.more {
                m.memory.store(cursor, &[start, key]).map_err(plain)?;
                record.more = 1;
            }
            Ok(record)
        })
    }

    /// Write text. The count is its length even if there is no room for it.
    fn write_text(&mut self, text: &str, address: usize, room: u32, out: usize) -> u32 {
        self.call(out, |m| {
            let record = Record {
                count: text.len() as u32,
                ..Record::default()
            };
            let plain = |problem| (problem, Record::default());
            m.memory
                .check::<u8>(address, room as usize)
                .map_err(plain)?;
            if record.count > room {
                return Err((Problem::Own(Own::BufferTooSmall), record));
            }
            m.memory.store(address, text.as_bytes()).map_err(plain)?;
            Ok(record)
        })
    }

    /// Why the last call had no value. Empty if it had one. Calls of this
    /// one, `occura_alloc` and `occura_free` do not count, so the caller can
    /// make room for the text.
    pub fn message(&mut self, address: usize, room: u32, out: usize) -> u32 {
        let problem = self.problem;
        let text = problem.map_or_else(String::new, |p| p.to_string());
        let status = self.write_text(&text, address, room, out);
        self.problem = problem;
        status
    }

    /// The message of the two codes of a batch row. The count is 0 for a code
    /// that this build does not know.
    pub fn status_message(
        &mut self,
        status: u32,
        reason: u32,
        address: usize,
        room: u32,
        out: usize,
    ) -> u32 {
        let text = occura_host::status_message(status, reason).unwrap_or_default();
        self.write_text(&text, address, room, out)
    }

    /// The versions as a JSON object.
    pub fn versions(&mut self, address: usize, room: u32, out: usize) -> u32 {
        let versions = occura_host::versions();
        // No name or version has a character that JSON escapes. A test parses it.
        let mut json = format!(
            r#"{{"engine":"{}","tzdb":"{}","profiles":{{"#,
            versions.engine, versions.tzdb
        );
        for (i, (format, profile)) in versions.profiles.iter().enumerate() {
            let comma = if i == 0 { "" } else { "," };
            let _ = write!(json, r#"{comma}"{}":"{profile}""#, format.name());
        }
        json.push('}');
        #[cfg(feature = "calendar")]
        let _ = write!(json, r#","icalendar":"{}""#, versions.icalendar);
        #[cfg(feature = "temporal")]
        let _ = write!(json, r#","temporal_spec":"{}""#, versions.temporal_spec);
        json.push('}');
        self.write_text(&json, address, room, out)
    }

    /// Open `rows` rows. `cells` has six (address, length) pairs per row, in
    /// the order of the arguments of `open`. With `keep`, the plans are kept,
    /// else a copy of the text. The value is a handle.
    ///
    /// For text that is not UTF-8 or not in a buffer, the value is its row.
    pub fn batch_open(&mut self, cells: usize, rows: u32, keep: bool, out: usize) -> u32 {
        self.call(out, |m| {
            let mut at = 0;
            let view = m.view(cells, rows as usize, &mut at);
            let view = view.map_err(|problem| (problem, Record::value(at as i64)))?;
            let object = if keep {
                let rows = view.rows().map_err(|p| (p, Record::default()))?;
                Object::Batch(Rc::new(opened(&rows)))
            } else {
                Object::Rows(OwnedRows::copy(&view))
            };
            Ok(m.insert(object))
        })
    }

    /// Read the cells. `at` is the row that failed.
    fn view(&self, cells: usize, rows: usize, at: &mut usize) -> Result<View<'_>, Problem> {
        let bad = Problem::Own(Own::BadBuffer);
        let cells = self
            .memory
            .load::<u32>(cells, rows.checked_mul(12).ok_or(bad)?)?;
        let mut view = View::default();
        for (row, cell) in cells.chunks_exact(12).enumerate() {
            *at = row;
            let text = |i: usize| (cell[2 * i] as usize, cell[2 * i + 1] as usize);
            view.format.push(self.text(text(0))?);
            view.text.push(self.text(text(1))?);
            view.start.push(self.optional(text(2))?);
            view.zone.push(self.optional(text(3))?);
            view.policy.push(self.optional(text(4))?);
            view.length.push(self.optional(text(5))?);
        }
        Ok(view)
    }

    /// The schedule of a row as a handle of its own, which outlives that of
    /// the batch.
    pub fn batch_row(&mut self, handle: u64, row: u32, out: usize) -> u32 {
        self.simple(out, |m| {
            let row = row as usize;
            let object = match m.objects.get(&handle) {
                Some(Object::Batch(batch)) => {
                    row_of(batch, row)?;
                    Object::Row(Rc::clone(batch), row)
                }
                Some(Object::Rows(rows)) => Object::Schedule(Box::new(rows.open(row)?)),
                _ => return Err(Problem::Own(Own::ClosedHandle)),
            };
            Ok(m.insert(object))
        })
    }

    /// The number of rows of a range within the batch. Checked before any
    /// column is copied, since that takes memory in proportion to the range.
    fn rows_in(&self, handle: u64, span: Span) -> Result<usize, Problem> {
        let rows = match self.objects.get(&handle) {
            Some(Object::Batch(batch)) => batch.len(),
            Some(Object::Rows(rows)) => rows.0.len(),
            _ => return Err(Problem::Own(Own::ClosedHandle)),
        };
        let range = span.range();
        if range.start > range.end || range.end > rows {
            return Err(SHAPE);
        }
        Ok(range.len())
    }

    fn cursors(&self, cursors: Cursors, n: usize) -> Result<Option<Vec<i64>>, Problem> {
        if cursors.each == 0 {
            return Ok(None);
        }
        self.memory.load(cursors.each, n).map(Some)
    }

    /// Check the output columns before any work, so that a call that fails
    /// has written nothing but its record.
    fn check_columns<T: Field>(&self, columns: Columns, n: usize) -> Result<(), Problem> {
        self.memory.check::<u32>(columns.status, n)?;
        self.memory.check::<u32>(columns.reason, n)?;
        self.memory.check::<T>(columns.last, n)
    }

    fn check_found(&self, found: Found) -> Result<(), Problem> {
        self.memory.check::<u32>(found.row, found.room as usize)?;
        self.memory.check::<i64>(found.unix, found.room as usize)
    }

    fn load_found(&self, found: Found) -> Result<(Vec<u64>, Vec<i64>), Problem> {
        let n = found.room as usize;
        let row = self.memory.load::<u32>(found.row, n)?;
        let unix = self.memory.load::<i64>(found.unix, n)?;
        Ok((row.into_iter().map(widen).collect(), unix))
    }

    fn store_found(&mut self, found: Found, row: &[u64], unix: &[i64]) -> Result<(), Problem> {
        let row: Vec<u32> = row.iter().copied().map(narrow).collect();
        self.memory.store(found.row, &row)?;
        self.memory.store(found.unix, unix)
    }

    /// `next` of each row.
    pub fn batch_next(
        &mut self,
        handle: u64,
        span: Span,
        cursors: Cursors,
        columns: Columns,
        out: usize,
    ) -> u32 {
        self.answers(handle, span, cursors, columns, out, |m, after, answers| {
            with_batch!(m, handle, batch => {
                let row = batch.next(span.range(), after, span.effort(), answers)?;
                Ok(Record::resume(0, row))
            })
        })
    }

    /// What the calls that begin with `next` have in common. `call` stores
    /// anything beside the answers.
    fn answers(
        &mut self,
        handle: u64,
        span: Span,
        cursors: Cursors,
        columns: Columns,
        out: usize,
        call: impl FnOnce(&mut Self, After<'_>, &mut Answers<'_>) -> Result<Record, Problem>,
    ) -> u32 {
        self.simple(out, |m| {
            let n = m.rows_in(handle, span)?;
            m.check_columns::<i64>(columns, n)?;
            let each = m.cursors(cursors, n)?;
            let after = each.as_deref().map_or(After::All(cursors.all), After::Each);
            let (mut status, mut reason, mut unix) = (vec![0; n], vec![0; n], vec![0; n]);
            let mut answers = Answers {
                status: &mut status,
                reason: &mut reason,
                unix: &mut unix,
            };
            let record = call(m, after, &mut answers)?;
            m.memory.store(columns.status, &status)?;
            m.memory.store(columns.reason, &reason)?;
            m.memory.store(columns.last, &unix)?;
            Ok(record)
        })
    }

    /// `next` of each row, and the least of them in `best`, of which `len`
    /// entries are in use. The count is the new `len`.
    #[allow(clippy::too_many_arguments)]
    pub fn batch_earliest(
        &mut self,
        handle: u64,
        span: Span,
        cursors: Cursors,
        columns: Columns,
        best: Found,
        len: u32,
        out: usize,
    ) -> u32 {
        self.answers(handle, span, cursors, columns, out, |m, after, answers| {
            m.check_found(best)?;
            // No more entries than these can be in use after the call.
            let most = len.saturating_add(span.range().len() as u32);
            let best = Found {
                room: best.room.min(most),
                ..best
            };
            let (mut row, mut unix) = m.load_found(best)?;
            let mut least = Earliest {
                row: &mut row,
                unix: &mut unix,
                len: len as usize,
            };
            let resume = with_batch!(m, handle, batch => {
                batch.earliest(span.range(), after, span.effort(), answers, &mut least)?
            });
            let record = Record::resume(least.len, resume);
            m.store_found(best, &row, &unix)?;
            Ok(record)
        })
    }

    /// `next` of each row, and the least of each group in `best`. `group` is
    /// the address of a `u32` for each row.
    #[allow(clippy::too_many_arguments)]
    pub fn batch_least(
        &mut self,
        handle: u64,
        span: Span,
        cursors: Cursors,
        columns: Columns,
        group: usize,
        best: Found,
        out: usize,
    ) -> u32 {
        self.answers(handle, span, cursors, columns, out, |m, after, answers| {
            let group = m.memory.load::<u32>(group, span.range().len())?;
            let (mut row, mut unix) = m.load_found(best)?;
            let mut least = Groups {
                row: &mut row,
                unix: &mut unix,
            };
            let resume = with_batch!(m, handle, batch => {
                batch.least(span.range(), &group, after, span.effort(), answers, &mut least)?
            });
            m.store_found(best, &row, &unix)?;
            Ok(Record::resume(0, resume))
        })
    }

    /// `between` of each row, or `overlapping` of each if `spans` has the
    /// addresses of the columns of starts and ends. The instants, which are
    /// the keys for `spans`, go to `items`. The count is the number of pairs
    /// or entries.
    #[allow(clippy::too_many_arguments)]
    pub fn batch_pages(
        &mut self,
        handle: u64,
        span: Span,
        window: Range<i64>,
        max_items: u32,
        columns: Columns,
        items: Found,
        spans: Option<(usize, usize)>,
        out: usize,
    ) -> u32 {
        self.simple(out, |m| {
            let n = m.rows_in(handle, span)?;
            m.check_columns::<u8>(columns, n)?;
            m.check_found(items)?;
            if let Some((starts, ends)) = spans {
                m.memory.check::<i64>(starts, items.room as usize)?;
                m.memory.check::<i64>(ends, items.room as usize)?;
            }
            // The rows cannot have more items than this, and the host API
            // asks for room for one row even if there is none.
            let most = max_items.saturating_mul(n.max(1) as u32);
            let room = items.room.min(most) as usize;
            let (mut status, mut reason, mut more) = (vec![0; n], vec![0; n], vec![false; n]);
            let (mut row, mut unix) = (vec![0; room], vec![0; room]);
            let each = if spans.is_some() { room } else { 0 };
            let (mut start, mut end) = (vec![0; each], vec![0; each]);
            let mut due = Due {
                status: &mut status,
                reason: &mut reason,
                more: &mut more,
            };
            let (used, resume) = with_batch!(m, handle, batch => {
                let (range, effort) = (span.range(), span.effort());
                if spans.is_some() {
                    let mut found = Entries {
                        row: &mut row,
                        key: &mut unix,
                        start: &mut start,
                        end: &mut end,
                    };
                    batch.spans(range, window, max_items, effort, &mut due, &mut found)?
                } else {
                    let mut found = Pairs {
                        row: &mut row,
                        unix: &mut unix,
                    };
                    batch.due(range, window, max_items, effort, &mut due, &mut found)?
                }
            });
            let more: Vec<u8> = more.into_iter().map(u8::from).collect();
            m.memory.store(columns.status, &status)?;
            m.memory.store(columns.reason, &reason)?;
            m.memory.store(columns.last, &more)?;
            m.store_found(items, &row[..used], &unix[..used])?;
            if let Some((starts, ends)) = spans {
                m.memory.store(starts, &start[..used])?;
                m.memory.store(ends, &end[..used])?;
            }
            Ok(Record::resume(used, resume))
        })
    }
}

fn widen(row: u32) -> u64 {
    if row == NO_ROW_32 {
        NO_ROW
    } else {
        row.into()
    }
}

/// A batch has fewer rows than 2³², since a call takes them as `u32`.
fn narrow(row: u64) -> u32 {
    u32::try_from(row).unwrap_or(NO_ROW_32)
}

const SHAPE: Problem = Problem::Host(Status::Invalid, Detail::BatchShape);

fn row_of(batch: &Batch, row: usize) -> Result<&Handle, Problem> {
    Ok(batch.get(row).ok_or(SHAPE)??)
}

fn open_names(
    format: &str,
    text: &str,
    start: Option<&str>,
    zone: Option<&str>,
    policy: Option<&str>,
    length: Option<&str>,
) -> Result<Handle, Stop> {
    let format = Format::from_name(format)?;
    let policy = policy.map(NamedPolicy::from_name).transpose()?;
    occura_host::open(format, text, start, zone, policy, length)
}

/// Borrowed columns.
#[derive(Debug, Default)]
struct View<'a> {
    format: Vec<&'a str>,
    text: Vec<&'a str>,
    start: Vec<Option<&'a str>>,
    zone: Vec<Option<&'a str>>,
    policy: Vec<Option<&'a str>>,
    length: Vec<Option<&'a str>>,
}

impl View<'_> {
    fn rows(&self) -> Result<Rows<'_>, Problem> {
        let rows = Rows::new(
            &self.format,
            &self.text,
            &self.start,
            &self.zone,
            &self.policy,
            &self.length,
        );
        Ok(rows?)
    }
}

/// Owned rows, with the arguments of `open` in their order.
#[derive(Debug)]
struct OwnedRows(Vec<[Option<Rc<str>>; 6]>);

impl OwnedRows {
    fn copy(view: &View<'_>) -> Self {
        // Cells that share their bytes share the copy.
        let mut copies = BTreeMap::<(*const u8, usize), Rc<str>>::new();
        let mut own = |text: Option<&str>| {
            text.map(|t| {
                let copy = copies.entry((t.as_ptr(), t.len()));
                Rc::clone(copy.or_insert_with(|| Rc::from(t)))
            })
        };
        let rows = 0..view.text.len();
        Self(
            rows.map(|i| {
                [
                    own(Some(view.format[i])),
                    own(Some(view.text[i])),
                    own(view.start[i]),
                    own(view.zone[i]),
                    own(view.policy[i]),
                    own(view.length[i]),
                ]
            })
            .collect(),
        )
    }

    fn view(&self) -> View<'_> {
        let mut view = View::default();
        for [format, text, start, zone, policy, length] in &self.0 {
            // `copy` always gives the first two.
            view.format.push(format.as_deref().unwrap_or_default());
            view.text.push(text.as_deref().unwrap_or_default());
            view.start.push(start.as_deref());
            view.zone.push(zone.as_deref());
            view.policy.push(policy.as_deref());
            view.length.push(length.as_deref());
        }
        view
    }

    fn open(&self, row: usize) -> Result<Handle, Problem> {
        let [format, text, start, zone, policy, length] = self.0.get(row).ok_or(SHAPE)?;
        Ok(open_names(
            format.as_deref().unwrap_or_default(),
            text.as_deref().unwrap_or_default(),
            start.as_deref(),
            zone.as_deref(),
            policy.as_deref(),
            length.as_deref(),
        )?)
    }
}

// At the end of the file, so that the lines above keep their numbers. Panics
// name them, and `occura_wasm.wasm` must not change with this feature.
#[cfg(feature = "calendar")]
mod calendar;
#[cfg(feature = "calendar")]
use calendar::{opened, Held};

/// What the handle of a batch keeps.
#[cfg(not(feature = "calendar"))]
type Held = Batch;

#[cfg(not(feature = "calendar"))]
fn opened(rows: &Rows<'_>) -> Held {
    rows.open()
}

#[cfg(feature = "temporal")]
mod temporal;
#[cfg(feature = "temporal")]
pub use temporal::TemporalArgs;
