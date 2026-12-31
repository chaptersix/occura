use crate::columns::{Cursors, Error};
use crate::evaluate::{Evaluator, Source};
use arrow_array::{ArrayRef, Int64Array, RecordBatch, StringArray};
use occura_host::{CalendarStop, NamedPolicy, ZoneSource};
use std::sync::Arc;

/// The events, to-dos and journal entries of a calendar file, one for each row.
#[derive(Debug)]
pub struct Calendar(occura_host::Calendar);

/// Read a calendar file, as `occura_host::open_calendar` does, with the policy
/// and the source of zones by their names. No policy is `pre-transition` and no
/// source is `bundled`. A fault inside an event is the status of its row.
pub fn open_calendar(
    text: &[u8],
    zone: Option<&str>,
    policy: Option<&str>,
    zones: Option<&str>,
) -> Result<Calendar, CalendarStop> {
    let policy = policy.map(NamedPolicy::from_name).transpose()?;
    let zones = zones.map(ZoneSource::from_name).transpose()?;
    occura_host::open_calendar(text, zone, policy, zones).map(Calendar)
}

impl Calendar {
    /// The number of rows.
    pub fn len(&self) -> usize {
        self.0.batch().len()
    }

    /// Whether the file has no rows.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// What each row is: the columns `kind`, `uid`, `method`, `line` and
    /// `fault_line`.
    pub fn rows(&self) -> Result<RecordBatch, Error> {
        let calendar = &self.0;
        let rows = 0..self.len();
        let text: fn(Vec<Option<&str>>) -> ArrayRef = |v| Arc::new(StringArray::from(v));
        // A file has at most 2^24 octets, so a line fits in an i64.
        let line = |line: Option<usize>| line.map(|line| line as i64);
        let columns = [
            (
                "kind",
                text(rows.clone().map(|r| calendar.kind(r)).collect()),
            ),
            ("uid", text(rows.clone().map(|r| calendar.uid(r)).collect())),
            (
                "method",
                text(rows.clone().map(|r| calendar.method(r)).collect()),
            ),
        ];
        let lines: Int64Array = rows.clone().map(|r| line(calendar.line(r))).collect();
        let faults: Int64Array = rows.map(|r| line(calendar.fault_line(r))).collect();
        let lines: [(&str, ArrayRef); 2] =
            [("line", Arc::new(lines)), ("fault_line", Arc::new(faults))];
        let columns = columns.into_iter().chain(lines);
        let columns = columns.map(|(name, array)| (name, array, true));
        Ok(RecordBatch::try_from_iter_with_nullable(columns)?)
    }

    /// [`Evaluator::next`] of the rows.
    pub fn next(
        &self,
        evaluator: &mut Evaluator<'_>,
        after: Cursors<'_>,
    ) -> Result<RecordBatch, Error> {
        evaluator.next_of(Source::Open(self.0.batch()), after)
    }

    /// [`Evaluator::due`] of the rows.
    pub fn due(
        &self,
        evaluator: &mut Evaluator<'_>,
        start: i64,
        end: i64,
        max_items: u32,
    ) -> Result<RecordBatch, Error> {
        evaluator.due_of(Source::Open(self.0.batch()), start..end, max_items)
    }

    /// [`Evaluator::spans`] of the rows.
    pub fn spans(
        &self,
        evaluator: &mut Evaluator<'_>,
        start: i64,
        end: i64,
        max_items: u32,
    ) -> Result<RecordBatch, Error> {
        evaluator.spans_of(Source::Open(self.0.batch()), start..end, max_items)
    }
}
