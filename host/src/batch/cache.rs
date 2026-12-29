//! Zones kept between calls.
use super::call::{chunked, due, earliest, least, next, spans, Source};
use super::{After, Answers, Batch, Due, Earliest, Effort, Entries, Groups, Pairs, Rows};
use crate::Stop;
use alloc::{collections::BTreeMap, string::String};
use core::{cell::RefCell, ops::Range};
use occura::recurrence::{Error, IanaZone};

/// Loaded zones, for a caller to keep between calls of [`Rows::with_cache`].
///
/// It never changes a result. Only bundled IANA names enter, so its size is
/// bounded however many calls use it.
#[derive(Debug, Default)]
pub struct ZoneCache {
    pub(super) zones: BTreeMap<String, IanaZone>,
}

impl ZoneCache {
    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// The zone of an exact name, loading it the first time.
    pub(super) fn load(&mut self, name: &str) -> Result<IanaZone, Error> {
        if let Some(zone) = self.zones.get(name) {
            return Ok(zone.clone());
        }
        let loaded = IanaZone::load(name)?;
        self.zones.insert(name.into(), loaded.clone());
        Ok(loaded)
    }
}

/// [`Rows`] that take their zones from a [`ZoneCache`], from
/// [`Rows::with_cache`]. Each call is that of `Rows`, with the same results,
/// status codes and effort.
#[derive(Debug)]
pub struct CachedRows<'a> {
    rows: Rows<'a>,
    /// Borrowed once for the length of a call, which never starts another.
    zones: RefCell<&'a mut ZoneCache>,
}

impl<'a> Rows<'a> {
    /// The same rows, whose calls load only the zones that `cache` does not
    /// have yet and leave them there.
    pub fn with_cache(&self, cache: &'a mut ZoneCache) -> CachedRows<'a> {
        CachedRows {
            rows: *self,
            zones: RefCell::new(cache),
        }
    }
}

impl Source for CachedRows<'_> {
    fn rows(&self) -> usize {
        self.rows.len()
    }
    fn chunks(&self, range: Range<usize>, each: &mut dyn FnMut(&Batch, Range<usize>) -> bool) {
        chunked(&self.rows, range, &mut self.zones.borrow_mut(), each);
    }
}

impl CachedRows<'_> {
    /// [`Rows::open`].
    pub fn open(&self) -> Batch {
        let mut zones = self.zones.borrow_mut();
        Batch::build(&self.rows, 0..self.rows.len(), &mut zones, true)
    }

    /// [`Rows::next`].
    ///
    /// # Errors
    ///
    /// As [`Batch::next`].
    pub fn next(
        &self,
        range: Range<usize>,
        after: After<'_>,
        effort: Effort,
        out: &mut Answers<'_>,
    ) -> Result<Option<usize>, Stop> {
        next(self, range, after, effort, out)
    }

    /// [`Rows::due`].
    ///
    /// # Errors
    ///
    /// As [`Batch::due`].
    pub fn due(
        &self,
        range: Range<usize>,
        window: Range<i64>,
        max_items: u32,
        effort: Effort,
        out: &mut Due<'_>,
        pairs: &mut Pairs<'_>,
    ) -> Result<(usize, Option<usize>), Stop> {
        due(self, range, window, max_items, effort, out, pairs)
    }

    /// [`Rows::spans`].
    ///
    /// # Errors
    ///
    /// As [`Batch::spans`].
    pub fn spans(
        &self,
        range: Range<usize>,
        window: Range<i64>,
        max_items: u32,
        effort: Effort,
        out: &mut Due<'_>,
        entries: &mut Entries<'_>,
    ) -> Result<(usize, Option<usize>), Stop> {
        spans(self, range, window, max_items, effort, out, entries)
    }

    /// [`Rows::earliest`].
    ///
    /// # Errors
    ///
    /// As [`Batch::earliest`].
    pub fn earliest(
        &self,
        range: Range<usize>,
        after: After<'_>,
        effort: Effort,
        out: &mut Answers<'_>,
        best: &mut Earliest<'_>,
    ) -> Result<Option<usize>, Stop> {
        earliest(self, range, after, effort, out, best)
    }

    /// [`Rows::least`].
    ///
    /// # Errors
    ///
    /// As [`Batch::least`].
    pub fn least(
        &self,
        range: Range<usize>,
        group: &[u32],
        after: After<'_>,
        effort: Effort,
        out: &mut Answers<'_>,
        best: &mut Groups<'_>,
    ) -> Result<Option<usize>, Stop> {
        least(self, range, group, after, effort, out, best)
    }
}
