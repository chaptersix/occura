use crate::columns::{seconds, Cursors, Error, Schedules};
use arrow_array::{
    Array, ArrayRef, BooleanArray, ListArray, RecordBatch, StringArray, StructArray,
    TimestampSecondArray, UInt32Array,
};
use arrow_buffer::{NullBuffer, OffsetBuffer};
use arrow_schema::{Field, Fields};
use occura_host::{After, Answers, Batch, Due, Effort, Entries, Pairs, Rows, Status, ZoneCache};
use std::ops::Range;
use std::sync::{atomic::AtomicBool, atomic::Ordering, Arc};

/// The limit on the work of one query unless another is given.
const EFFORT: u32 = 100_000;
/// One more than the host accepts for `max_items`. It refuses every greater
/// number in the same way, and would need room for as many items.
const MAX_ITEMS: u32 = 65_537;
/// The items that one call to the host has room for, at least.
const ROOM: usize = 1 << 16;

/// Evaluates schedules. It keeps the zones that it has loaded, which never
/// changes a result.
#[derive(Debug)]
pub struct Evaluator<'a> {
    zones: ZoneCache,
    effort: Effort,
    cancel: Option<&'a AtomicBool>,
}

impl Default for Evaluator<'_> {
    fn default() -> Self {
        Self::new()
    }
}

/// The rows that a call asks.
pub(crate) enum Source<'a> {
    Text(Schedules<'a>),
    Open(&'a Batch),
}

impl Source<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Text(rows) => rows.len(),
            Self::Open(batch) => batch.len(),
        }
    }

    fn valid(&self, row: usize) -> bool {
        match self {
            Self::Text(rows) => rows.valid[row],
            Self::Open(_) => true,
        }
    }
}

/// Call a method of the rows or the batch, with its zones and flag.
macro_rules! call {
    ($source:expr, $zones:expr, $cancel:expr, $method:ident($($arg:expr),*)) => {
        match $source {
            Source::Text(s) => {
                let rows = Rows::new(&s.format, &s.text, &s.start, &s.zone, &s.policy, &s.length)?;
                let rows = match $cancel {
                    Some(flag) => rows.until(flag),
                    None => rows,
                };
                rows.with_cache($zones).$method($($arg),*)
            }
            Source::Open(batch) => match $cancel {
                Some(flag) => batch.until(flag).$method($($arg),*),
                None => batch.$method($($arg),*),
            },
        }
    };
}

/// The instants of a column, in UTC.
fn timestamps(values: Vec<i64>, nulls: Option<NullBuffer>) -> TimestampSecondArray {
    TimestampSecondArray::new(values.into(), nulls).with_timezone("UTC")
}

fn nulls(valid: &[bool]) -> Option<NullBuffer> {
    let nulls = NullBuffer::from(valid.to_vec());
    (nulls.null_count() > 0).then_some(nulls)
}

/// The columns `status` and `reason` of the rows that are valid.
fn codes(status: Vec<u32>, reason: Vec<u32>, valid: &[bool]) -> [(&'static str, ArrayRef); 2] {
    let column = |values: Vec<u32>| Arc::new(UInt32Array::new(values.into(), nulls(valid)));
    [("status", column(status)), ("reason", column(reason))]
}

fn batch_of(
    columns: impl IntoIterator<Item = (&'static str, ArrayRef)>,
) -> Result<RecordBatch, Error> {
    let columns = columns.into_iter().map(|(name, array)| (name, array, true));
    Ok(RecordBatch::try_from_iter_with_nullable(columns)?)
}

/// The items of `due` and `spans`: their rows, and `N` instants for each.
struct Found<const N: usize> {
    row: Vec<u64>,
    values: [Vec<i64>; N],
}

impl<'a> Evaluator<'a> {
    /// An evaluator with an effort of 100,000 for each row and no other limit.
    pub fn new() -> Self {
        Self {
            zones: ZoneCache::new(),
            effort: Effort {
                row: EFFORT,
                call: u64::MAX,
            },
            cancel: None,
        }
    }

    /// The limit on the work of each row.
    pub fn effort(mut self, row: u32) -> Self {
        self.effort.row = row;
        self
    }

    /// The limit of a call, of which every attempted row takes its effort. The
    /// rows after it have the status `not-attempted`.
    pub fn call_effort(mut self, call: u64) -> Self {
        self.effort.call = call;
        self
    }

    /// End calls before their next row once the flag is true. Those rows have
    /// the status `not-attempted`.
    pub fn until(mut self, cancel: &'a AtomicBool) -> Self {
        self.cancel = Some(cancel);
        self
    }

    /// The least occurrence of each row strictly after its cursor: the columns
    /// `status`, `reason` and `next`, which is null unless the status is 0.
    pub fn next(
        &mut self,
        schedules: &Schedules<'_>,
        after: Cursors<'_>,
    ) -> Result<RecordBatch, Error> {
        self.next_of(Source::Text(schedules.clone()), after)
    }

    pub(crate) fn next_of(
        &mut self,
        source: Source<'_>,
        after: Cursors<'_>,
    ) -> Result<RecordBatch, Error> {
        let n = source.len();
        let mut valid: Vec<bool> = (0..n).map(|row| source.valid(row)).collect();
        let each = match after {
            Cursors::All(_) => None,
            Cursors::Each(array) => {
                if array.len() != n {
                    return Err(Error::Input("after and text differ in length".into()));
                }
                let values = seconds(array)?;
                let each = values.iter().zip(&mut valid).map(|(value, valid)| {
                    *valid &= value.is_some();
                    value.unwrap_or(0)
                });
                Some(each.collect::<Vec<_>>())
            }
        };
        let after = match (&each, after) {
            (Some(each), _) => After::Each(each),
            (None, Cursors::All(after)) => After::All(after),
            (None, Cursors::Each(_)) => unreachable!("a column was read"),
        };
        let mut status = vec![Status::NotAttempted.code(); n];
        let (mut reason, mut unix) = (vec![0; n], vec![0; n]);
        let mut out = Answers {
            status: &mut status,
            reason: &mut reason,
            unix: &mut unix,
        };
        call!(
            &source,
            &mut self.zones,
            self.cancel,
            next(0..n, after, self.effort, &mut out)
        )?;
        let found: Vec<bool> = status
            .iter()
            .zip(&valid)
            .map(|(&status, &valid)| valid && status == Status::Ok.code())
            .collect();
        let next = Arc::new(timestamps(unix, nulls(&found)));
        let next: [(&str, ArrayRef); 1] = [("next", next)];
        batch_of(codes(status, reason, &valid).into_iter().chain(next))
    }

    /// The first `max_items` occurrences of each row in `[start, end)`, in Unix
    /// seconds: the columns `status`, `reason`, `more` and `items`, a list of
    /// timestamps.
    pub fn due(
        &mut self,
        schedules: &Schedules<'_>,
        start: i64,
        end: i64,
        max_items: u32,
    ) -> Result<RecordBatch, Error> {
        self.due_of(Source::Text(schedules.clone()), start..end, max_items)
    }

    pub(crate) fn due_of(
        &mut self,
        source: Source<'_>,
        window: Range<i64>,
        max_items: u32,
    ) -> Result<RecordBatch, Error> {
        let (effort, cancel) = (self.effort, self.cancel);
        let zones = &mut self.zones;
        self::pages::<1>(
            &source,
            effort,
            cancel,
            max_items,
            |rows, effort, out, row, values, max| {
                let [unix] = values;
                let mut pairs = Pairs { row, unix };
                Ok(call!(
                    &source,
                    &mut *zones,
                    cancel,
                    due(rows, window.clone(), max, effort, out, &mut pairs)
                )?)
            },
        )
        .and_then(|(columns, offsets, [unix])| {
            let items = timestamps(unix, None);
            list(columns, offsets, Arc::new(items))
        })
    }

    /// The first `max_items` occurrences of each row that overlap
    /// `[start, end)`: the columns `status`, `reason`, `more` and `items`, a
    /// list of structs with `key`, `start` and `end`.
    pub fn spans(
        &mut self,
        schedules: &Schedules<'_>,
        start: i64,
        end: i64,
        max_items: u32,
    ) -> Result<RecordBatch, Error> {
        self.spans_of(Source::Text(schedules.clone()), start..end, max_items)
    }

    pub(crate) fn spans_of(
        &mut self,
        source: Source<'_>,
        window: Range<i64>,
        max_items: u32,
    ) -> Result<RecordBatch, Error> {
        let (effort, cancel) = (self.effort, self.cancel);
        let zones = &mut self.zones;
        self::pages::<3>(
            &source,
            effort,
            cancel,
            max_items,
            |rows, effort, out, row, values, max| {
                let [key, start, end] = values;
                let mut entries = Entries {
                    row,
                    key,
                    start,
                    end,
                };
                Ok(call!(
                    &source,
                    &mut *zones,
                    cancel,
                    spans(rows, window.clone(), max, effort, out, &mut entries)
                )?)
            },
        )
        .and_then(|(columns, offsets, values)| {
            let [key, start, end] = values.map(|v| Arc::new(timestamps(v, None)) as ArrayRef);
            let field = |name| {
                let kind = key.data_type().clone();
                Arc::new(Field::new(name, kind, false))
            };
            let fields = Fields::from(vec![field("key"), field("start"), field("end")]);
            let items = StructArray::try_new(fields, vec![key.clone(), start, end], None)?;
            list(columns, offsets, Arc::new(items))
        })
    }
}

/// The columns of the rows of `due` and `spans`.
struct PageColumns {
    status: Vec<u32>,
    reason: Vec<u32>,
    more: Vec<bool>,
    valid: Vec<bool>,
}

/// Ask `ask` until every row is answered, the limit of the call is reached or
/// it is cancelled. Gives where the items of each row end.
type Paged<const N: usize> = (PageColumns, Vec<usize>, [Vec<i64>; N]);

fn pages<const N: usize>(
    source: &Source<'_>,
    mut effort: Effort,
    cancel: Option<&AtomicBool>,
    max_items: u32,
    mut ask: impl FnMut(
        Range<usize>,
        Effort,
        &mut Due<'_>,
        &mut [u64],
        [&mut [i64]; N],
        u32,
    ) -> Result<(usize, Option<usize>), Error>,
) -> Result<Paged<N>, Error> {
    let n = source.len();
    let mut status = vec![Status::NotAttempted.code(); n];
    let (mut reason, mut more) = (vec![0; n], vec![false; n]);
    let max_items = max_items.min(MAX_ITEMS);
    let room = ROOM.max(max_items as usize);
    let mut row = vec![0; room];
    let mut buffers: [Vec<i64>; N] = std::array::from_fn(|_| vec![0; room]);
    let mut found = Found::<N> {
        row: Vec::new(),
        values: std::array::from_fn(|_| Vec::new()),
    };
    let mut from = 0;
    loop {
        let mut out = Due {
            status: &mut status[from..],
            reason: &mut reason[from..],
            more: &mut more[from..],
        };
        let columns = buffers.each_mut().map(Vec::as_mut_slice);
        let (used, resume) = ask(from..n, effort, &mut out, &mut row, columns, max_items)?;
        found.row.extend_from_slice(&row[..used]);
        for (to, buffer) in found.values.iter_mut().zip(&buffers) {
            to.extend_from_slice(&buffer[..used]);
        }
        let end = resume.unwrap_or(n);
        let attempted = (end - from) as u64;
        effort.call = effort
            .call
            .saturating_sub(attempted.saturating_mul(effort.row.into()));
        let cancelled = cancel.is_some_and(|flag| flag.load(Ordering::Relaxed));
        // A call that answered no row would not answer one the next time.
        match resume {
            Some(next) if next > from && !cancelled => from = next,
            _ => break,
        }
    }
    // Where the items of each row end.
    let mut offsets = Vec::with_capacity(n);
    let mut at = 0;
    for i in 0..n {
        while at < found.row.len() && found.row[at] == i as u64 {
            at += 1;
        }
        offsets.push(at);
    }
    let valid = (0..n).map(|row| source.valid(row)).collect();
    let columns = PageColumns {
        status,
        reason,
        more,
        valid,
    };
    Ok((columns, offsets, found.values))
}

fn list(columns: PageColumns, offsets: Vec<usize>, items: ArrayRef) -> Result<RecordBatch, Error> {
    let PageColumns {
        status,
        reason,
        more,
        valid,
    } = columns;
    let too_long = || Error::Input("more items than a list column holds. Ask fewer rows".into());
    let mut ends = vec![0];
    for end in offsets {
        ends.push(i32::try_from(end).map_err(|_| too_long())?);
    }
    let field = Arc::new(Field::new("item", items.data_type().clone(), false));
    let list = ListArray::try_new(field, OffsetBuffer::new(ends.into()), items, nulls(&valid))?;
    let more = BooleanArray::new(more.into(), nulls(&valid));
    let rest: [(&str, ArrayRef); 2] = [("more", Arc::new(more)), ("items", Arc::new(list))];
    batch_of(codes(status, reason, &valid).into_iter().chain(rest))
}

/// The message of each pair of status and reason codes, such as the columns of
/// a result. Null for a null and for a code that this build does not know.
pub fn status_messages(status: &UInt32Array, reason: &UInt32Array) -> Result<StringArray, Error> {
    if status.len() != reason.len() {
        return Err(Error::Input("status and reason differ in length".into()));
    }
    let rows = status.iter().zip(reason.iter());
    Ok(rows
        .map(|(status, reason)| occura_host::status_message(status?, reason?))
        .collect())
}
