use super::columns::Rows;
use crate::handle::open_in;
use crate::{Format, Handle, NamedPolicy, Stop};
use alloc::{collections::BTreeMap, vec::Vec};
use core::ops::Range;
use occura::recurrence::{Error, IanaZone};

/// Zones by name. Only bundled names enter, so the size is bounded.
pub(super) type Zones<'a> = BTreeMap<&'a str, IanaZone>;

#[derive(Debug)]
pub(super) struct Entry {
    pub handle: Result<Handle, Stop>,
    /// Whether several rows have this entry.
    pub shared: bool,
}

/// Opened schedules, one per row, for repeated calls.
///
/// Equal rows share one schedule and each zone is loaded once. A row that
/// could not be opened keeps its status. A batch is immutable and can be
/// shared between threads, each with its own range of rows.
#[derive(Debug)]
pub struct Batch {
    entries: Vec<Entry>,
    /// The entry of each row.
    rows: Vec<usize>,
}

type Key<'a> = (
    &'a str,
    &'a str,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
);

impl<'a> Rows<'a> {
    /// Open every row and keep the schedules. The columns can be freed.
    pub fn open(&self) -> Batch {
        Batch::build(self, 0..self.len(), &mut Zones::new(), true)
    }

    fn key(&self, i: usize) -> Key<'a> {
        (
            self.text[i],
            self.format[i],
            self.start[i],
            self.zone[i],
            self.policy[i],
            self.length[i],
        )
    }

    fn open_row(&self, i: usize, zones: &mut Zones<'a>) -> Result<Handle, Stop> {
        let (text, format, start, zone, policy, length) = self.key(i);
        let format = Format::from_name(format)?;
        let policy = policy.map(NamedPolicy::from_name).transpose()?;
        let mut load = |name: &'a str| -> Result<IanaZone, Error> {
            if let Some(zone) = zones.get(name) {
                return Ok(zone.clone());
            }
            let loaded = IanaZone::load(name)?;
            zones.insert(name, loaded.clone());
            Ok(loaded)
        };
        open_in(format, text, start, zone, policy, length, &mut load)
    }
}

impl Batch {
    /// Open a range of rows. `share` is off only in tests.
    pub(super) fn build<'a>(
        rows: &Rows<'a>,
        range: Range<usize>,
        zones: &mut Zones<'a>,
        share: bool,
    ) -> Self {
        let first = if share {
            firsts(rows, range.clone())
        } else {
            (0..range.len()).collect()
        };
        let distinct = first.iter().enumerate().filter(|&(i, &f)| i == f).count();
        let mut entries: Vec<Entry> = Vec::with_capacity(distinct);
        // Replace the first equal row, which is never later, by its entry.
        let mut ids = first;
        for i in 0..ids.len() {
            if ids[i] == i {
                ids[i] = entries.len();
                entries.push(Entry {
                    handle: rows.open_row(range.start + i, zones),
                    shared: false,
                });
            } else {
                ids[i] = ids[ids[i]];
                entries[ids[i]].shared = true;
            }
        }
        Self { entries, rows: ids }
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether there are no rows.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The schedule of a row, or why it could not be opened. `None` past the
    /// last row.
    pub fn get(&self, row: usize) -> Option<Result<&Handle, Stop>> {
        let entry = &self.entries[*self.rows.get(row)?];
        Some(entry.handle.as_ref().map_err(|stop| *stop))
    }

    #[cfg(test)]
    pub(super) fn entries(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn handle(&self, row: usize) -> Result<&Handle, Stop> {
        let entry = &self.entries[self.rows[row]];
        entry.handle.as_ref().map_err(|stop| *stop)
    }

    /// For each row of a range, the position in it of the first row with the
    /// same schedule and cursor. Empty if no row repeats another.
    pub(super) fn repeats(&self, range: Range<usize>, after: impl Fn(usize) -> i64) -> Vec<usize> {
        let n = range.len();
        let ids = self.rows[range].iter().enumerate();
        let mut keys: Vec<(usize, i64, usize)> = ids
            .filter(|&(_, &id)| self.entries[id].shared)
            .map(|(i, &id)| (id, after(i), i))
            .collect();
        if keys.is_empty() {
            return Vec::new();
        }
        keys.sort_unstable();
        let mut first: Vec<usize> = (0..n).collect();
        for pair in keys.windows(2) {
            if (pair[0].0, pair[0].1) == (pair[1].0, pair[1].1) {
                first[pair[1].2] = first[pair[0].2];
            }
        }
        first
    }
}

/// Longer text and names are always refused, so reading them to find equal
/// rows is a waste: `open` refuses them for their size. A longer value in the
/// `length` column can be valid, with leading zeros, and is opened by itself.
const TEXT_BYTES: usize = 65_536;
const NAME_BYTES: usize = 255;

fn sharable(&(text, format, start, zone, policy, length): &Key<'_>) -> bool {
    let names = [Some(format), start, zone, policy, length];
    text.len() <= TEXT_BYTES && names.iter().flatten().all(|n| n.len() <= NAME_BYTES)
}

/// For each row of a range, the position in it of the first equal row.
/// A row with a value too long to compare stands for itself.
fn firsts(rows: &Rows<'_>, range: Range<usize>) -> Vec<usize> {
    let key = |i: usize| rows.key(range.start + i);
    let rows = (0..range.len()).filter(|&i| sharable(&key(i)));
    let mut order: Vec<(u64, usize)> = rows.map(|i| (hash(&key(i)), i)).collect();
    // The hash only avoids most comparisons of text. Rows made to collide
    // cost comparisons, never more than a sort.
    order.sort_unstable_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| key(a.1).cmp(&key(b.1)))
            .then(a.1.cmp(&b.1))
    });
    let mut first: Vec<usize> = (0..range.len()).collect();
    for pair in order.windows(2) {
        let ((a, i), (b, j)) = (pair[0], pair[1]);
        if a == b && key(i) == key(j) {
            first[j] = first[i];
        }
    }
    first
}

/// FNV-1a over the columns. Equality never depends on it.
fn hash(&(text, format, start, zone, policy, length): &Key<'_>) -> u64 {
    let parts = [Some(text), Some(format), start, zone, policy, length];
    parts.iter().fold(0xcbf2_9ce4_8422_2325, |h, part| {
        let bytes = part.unwrap_or_default().bytes().chain([0xff]);
        bytes.fold(h, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    })
}

// At the end of the file, so that the lines above keep their numbers. The
// WebAssembly module contains them, and goes without this feature.
#[cfg(feature = "ical")]
impl Batch {
    /// A row for each handle.
    pub(crate) fn of(handles: Vec<Result<Handle, Stop>>) -> Self {
        let entry = |handle| Entry {
            handle,
            shared: false,
        };
        Self {
            rows: (0..handles.len()).collect(),
            entries: handles.into_iter().map(entry).collect(),
        }
    }
}
