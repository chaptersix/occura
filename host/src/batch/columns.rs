use crate::{Detail, Status, Stop};
use core::{ops::Range, sync::atomic::AtomicBool};

/// No row. See [`Groups`].
pub const NO_ROW: u64 = u64::MAX;

pub(super) const SHAPE: Stop = Stop::new(Status::Invalid, Detail::BatchShape);

/// Accept lengths that all equal `n`.
pub(super) fn same<const N: usize>(n: usize, lengths: [usize; N]) -> Result<(), Stop> {
    if lengths.iter().all(|&l| l == n) {
        Ok(())
    } else {
        Err(SHAPE)
    }
}

/// The columns of a batch, one row per schedule. Row `i` stands for
/// [`open`](crate::open) with the values at `i`, where `format` and `policy`
/// are names and `length` is the value of a DURATION.
///
/// The calls of this type open the schedules they need, answer and discard
/// them, in chunks of at most 4,096 rows. Use [`Rows::open`] to keep them.
#[derive(Debug, Clone, Copy)]
pub struct Rows<'a> {
    pub(super) format: &'a [&'a str],
    pub(super) text: &'a [&'a str],
    pub(super) start: &'a [Option<&'a str>],
    pub(super) zone: &'a [Option<&'a str>],
    pub(super) policy: &'a [Option<&'a str>],
    pub(super) length: &'a [Option<&'a str>],
    pub(super) cancel: Option<&'a AtomicBool>,
}

impl<'a> Rows<'a> {
    /// Combine columns of one length. Nothing is read yet.
    ///
    /// # Errors
    ///
    /// [`Detail::BatchShape`] if the lengths differ.
    pub fn new(
        format: &'a [&'a str],
        text: &'a [&'a str],
        start: &'a [Option<&'a str>],
        zone: &'a [Option<&'a str>],
        policy: &'a [Option<&'a str>],
        length: &'a [Option<&'a str>],
    ) -> Result<Self, Stop> {
        same(
            text.len(),
            [
                format.len(),
                start.len(),
                zone.len(),
                policy.len(),
                length.len(),
            ],
        )?;
        Ok(Self {
            format,
            text,
            start,
            zone,
            policy,
            length,
            cancel: None,
        })
    }

    /// The same rows, whose calls stop before the next row once `cancel` is
    /// true, as if their effort had run out there. [`Rows::with_cache`] keeps
    /// this. [`Rows::open`] takes no notice of it, and neither does the
    /// [`Batch`](crate::Batch) that it returns: see
    /// [`Batch::until`](crate::Batch::until).
    ///
    /// The call only reads the flag, so whoever sets it has to clear it before
    /// the call that resumes. The load is relaxed: the flag orders no other
    /// memory.
    pub fn until(self, cancel: &'a AtomicBool) -> Self {
        Self {
            cancel: Some(cancel),
            ..self
        }
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.text.len()
    }

    /// Whether there are no rows.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// The cursors of a `next` call.
#[derive(Debug, Clone, Copy)]
pub enum After<'a> {
    /// One for every row.
    All(i64),
    /// One per row of the range.
    Each(&'a [i64]),
}

impl After<'_> {
    pub(super) fn at(&self, i: usize) -> i64 {
        match self {
            Self::All(t) => *t,
            Self::Each(ts) => ts[i],
        }
    }
}

/// The limits of a batch call.
#[derive(Debug, Clone, Copy)]
pub struct Effort {
    /// For each row, as in [`Handle::next`](crate::Handle::next).
    pub row: u32,
    /// For the call. Every attempted row takes `row` from it, whatever its
    /// query needs, so the call attempts at most `call / row` rows.
    pub call: u64,
}

impl Effort {
    /// How many of `n` rows the call can attempt.
    pub(super) fn rows(self, n: usize) -> usize {
        match self.call.checked_div(self.row.into()) {
            Some(rows) => usize::try_from(rows).map_or(n, |rows| rows.min(n)),
            None => n,
        }
    }
}

/// The result of each row in the range of a call, in columns of its length.
#[derive(Debug)]
pub struct Answers<'a> {
    /// [`Status::code`].
    pub status: &'a mut [u32],
    /// [`Detail::code`].
    pub reason: &'a mut [u32],
    /// The next occurrence. 0 unless the status is 0.
    pub unix: &'a mut [i64],
}

/// The state of each row in the range of a `due` or `spans` call, in columns
/// of its length.
#[derive(Debug)]
pub struct Due<'a> {
    /// [`Status::code`].
    pub status: &'a mut [u32],
    /// [`Detail::code`].
    pub reason: &'a mut [u32],
    /// Whether the window holds more than the items written for the row. Its
    /// last item is then a cursor: its instant for
    /// [`Handle::resume`](crate::Handle::resume) after `due`, and its start
    /// and key for [`Handle::resume_overlapping`](crate::Handle::resume_overlapping)
    /// after `spans`.
    pub more: &'a mut [bool],
}

/// The occurrences that a `due` call found, by row and then by instant. The
/// columns have one length, which caps the items of the call.
#[derive(Debug)]
pub struct Pairs<'a> {
    /// The row, counted from the first of the batch.
    pub row: &'a mut [u64],
    /// The occurrence.
    pub unix: &'a mut [i64],
}

/// The occurrences that a `spans` call found, by row and then by start. The
/// columns have one length, which caps the items of the call.
#[derive(Debug)]
pub struct Entries<'a> {
    /// The row, counted from the first of the batch.
    pub row: &'a mut [u64],
    /// What names the occurrence in its schedule. See [`Occurrence`](crate::Occurrence::key).
    pub key: &'a mut [i64],
    /// The start.
    pub start: &'a mut [i64],
    /// The end, which is exclusive.
    pub end: &'a mut [i64],
}

/// The least results of `next` calls, by instant and then by row. The columns
/// have one length, the most results to keep.
///
/// A call adds to the first `len` entries, so the next range or the rest of
/// an interrupted one can use the same value.
#[derive(Debug)]
pub struct Earliest<'a> {
    /// The row, counted from the first of the batch.
    pub row: &'a mut [u64],
    /// The occurrence.
    pub unix: &'a mut [i64],
    /// How many entries are in use. 0 to begin with.
    pub len: usize,
}

/// The least result of `next` calls in each group. A group is an index into
/// the columns, which have one length.
///
/// A call keeps the lesser of its results and what is there, so the next
/// range or the rest of an interrupted one can use the same value.
#[derive(Debug)]
pub struct Groups<'a> {
    /// The row, counted from the first of the batch. [`NO_ROW`] to begin with
    /// and for a group without a result.
    pub row: &'a mut [u64],
    /// The occurrence, if there is a row.
    pub unix: &'a mut [i64],
}

/// The length of a range within `rows` rows.
pub(super) fn span(rows: usize, range: &Range<usize>) -> Result<usize, Stop> {
    if range.end > rows {
        return Err(SHAPE);
    }
    range.end.checked_sub(range.start).ok_or(SHAPE)
}
